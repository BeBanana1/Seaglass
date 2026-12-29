package dev.seaglass.mobile

import android.os.SystemClock
import androidx.annotation.OptIn
import androidx.media3.common.ForwardingPlayer
import androidx.media3.common.MediaItem
import androidx.media3.common.Player
import androidx.media3.common.util.UnstableApi
import androidx.media3.exoplayer.ExoPlayer

/**
 * The player as the session sees it: play, pause, seek, next, previous, repeat and shuffle
 * go back to Rust, which holds the queue (like SMTC on the desktop). Nothing is applied
 * directly to the ExoPlayer, and what the session has no business doing (changing the
 * entries, the speed, the volume) is not offered to controllers (gitea#254).
 */
@OptIn(UnstableApi::class)
class RemotePlayer(player: ExoPlayer) : ForwardingPlayer(player) {
    companion object {
        /**
         * Commands never offered: ExoPlayer's window (current track + next one) and its
         * volume belong to the engine, driven by Rust. Also removed from the commands
         * granted to controllers in `onConnect`. `COMMAND_SET_MEDIA_ITEM` is granted since
         * #204 (Android Auto plays through it), to the callers `CarCallers` allows only
         * (#245), and the items never reach ExoPlayer. Nor do the track selection (it could
         * turn the audio off or route around the equalizer), the audio attributes, the
         * playlist metadata and the video surface (#268). The device volume stays: any app
         * can change the music stream through `AudioManager` without a permission.
         */
        val BLOCKED = intArrayOf(
            Player.COMMAND_CHANGE_MEDIA_ITEMS,
            Player.COMMAND_SEEK_TO_MEDIA_ITEM,
            Player.COMMAND_SEEK_TO_DEFAULT_POSITION,
            Player.COMMAND_SET_SPEED_AND_PITCH,
            Player.COMMAND_SET_VOLUME,
            Player.COMMAND_SET_TRACK_SELECTION_PARAMETERS,
            Player.COMMAND_SET_AUDIO_ATTRIBUTES,
            Player.COMMAND_SET_PLAYLIST_METADATA,
            Player.COMMAND_SET_VIDEO_SURFACE,
        )

        /** The session's `play` after a choice in the car comes within this window. */
        private const val CAR_PLAY_WINDOW_MS = 1_500L
    }

    /** Session listeners: notified when Rust changes the repeat or the shuffle. */
    private val listeners = mutableListOf<Player.Listener>()

    /** Time of the last choice in the car (`SystemClock.elapsedRealtime`), 0: none. */
    private var carSelectedAt = 0L

    override fun addListener(listener: Player.Listener) {
        if (listener !in listeners) listeners.add(listener)
        super.addListener(listener)
    }

    override fun removeListener(listener: Player.Listener) {
        listeners.remove(listener)
        super.removeListener(listener)
    }

    /** Rust starts the chosen list itself: the session's next `play` is not forwarded. */
    fun carSelected() {
        carSelectedAt = SystemClock.elapsedRealtime()
    }

    private fun takeCarSelection(): Boolean {
        val pending = carSelectedAt != 0L &&
            SystemClock.elapsedRealtime() - carSelectedAt < CAR_PLAY_WINDOW_MS
        carSelectedAt = 0L
        return pending
    }

    override fun play() {
        if (!takeCarSelection()) Playback.command("play")
    }

    override fun pause() {
        carSelectedAt = 0L
        Playback.command("pause")
    }

    override fun setPlayWhenReady(playWhenReady: Boolean) {
        if (!playWhenReady) {
            carSelectedAt = 0L
            return Playback.command("pause")
        }
        if (!takeCarSelection()) Playback.command("play")
    }

    // The session prepares an idle player before `play`: Rust is the one reloading the track.
    override fun prepare() {}

    override fun stop() {
        carSelectedAt = 0L
        Playback.command("pause")
    }

    // Entries set by the session (car, #204): Rust has already been asked to play them.
    override fun setMediaItem(mediaItem: MediaItem) {}

    override fun setMediaItem(mediaItem: MediaItem, startPositionMs: Long) {}

    override fun setMediaItem(mediaItem: MediaItem, resetPosition: Boolean) {}

    override fun setMediaItems(mediaItems: MutableList<MediaItem>) {}

    override fun setMediaItems(mediaItems: MutableList<MediaItem>, resetPosition: Boolean) {}

    override fun setMediaItems(mediaItems: MutableList<MediaItem>, startIndex: Int, startPositionMs: Long) {}

    override fun seekToNext() = Playback.command("next")

    override fun seekToNextMediaItem() = Playback.command("next")

    override fun seekToPrevious() = Playback.command("previous")

    override fun seekToPreviousMediaItem() = Playback.command("previous")

    override fun seekTo(positionMs: Long) = Playback.command("seek", positionMs)

    override fun seekTo(mediaItemIndex: Int, positionMs: Long) {
        if (mediaItemIndex == currentMediaItemIndex) Playback.command("seek", positionMs)
    }

    override fun seekToDefaultPosition() = Playback.command("seek", 0L)

    override fun seekToDefaultPosition(mediaItemIndex: Int) {
        if (mediaItemIndex == currentMediaItemIndex) Playback.command("seek", 0L)
    }

    override fun seekBack() =
        Playback.command("seek", (currentPosition - seekBackIncrement).coerceAtLeast(0L))

    override fun seekForward() =
        Playback.command("seek", currentPosition + seekForwardIncrement)

    // Repeat and shuffle of the queue, not of ExoPlayer's window: its repeat is only used
    // for "repeat the track" (`loop`) and ignores "repeat the queue".
    override fun setRepeatMode(repeatMode: Int) = Playback.setRepeat(
        when (repeatMode) {
            Player.REPEAT_MODE_ONE -> "one"
            Player.REPEAT_MODE_ALL -> "all"
            else -> "off"
        },
    )

    override fun getRepeatMode(): Int = when (Playback.modes.repeat) {
        "one" -> Player.REPEAT_MODE_ONE
        "all" -> Player.REPEAT_MODE_ALL
        else -> Player.REPEAT_MODE_OFF
    }

    override fun setShuffleModeEnabled(shuffleModeEnabled: Boolean) = Playback.setShuffle(shuffleModeEnabled)

    override fun getShuffleModeEnabled(): Boolean = Playback.modes.shuffle

    /**
     * Tells the session the queue's modes (main thread). It does not reread the getters: it
     * takes the value from the events, and ExoPlayer emits its own repeat, which only knows
     * "repeat the track". So this follows both the state received from Rust (`sessionModes`)
     * and any change of ExoPlayer's repeat (`loop`): they come in either order (#458).
     */
    fun modesChanged() {
        val repeat = repeatMode
        val shuffle = shuffleModeEnabled
        for (listener in listeners.toList()) {
            listener.onRepeatModeChanged(repeat)
            listener.onShuffleModeEnabledChanged(shuffle)
        }
    }

    // The window often has a single entry: next and previous are always offered.
    override fun getAvailableCommands(): Player.Commands = super.getAvailableCommands()
        .buildUpon()
        .addAll(
            Player.COMMAND_PLAY_PAUSE,
            Player.COMMAND_SEEK_TO_NEXT,
            Player.COMMAND_SEEK_TO_NEXT_MEDIA_ITEM,
            Player.COMMAND_SEEK_TO_PREVIOUS,
            Player.COMMAND_SEEK_TO_PREVIOUS_MEDIA_ITEM,
        )
        .removeAll(*BLOCKED)
        .build()

    override fun isCommandAvailable(command: Int): Boolean = availableCommands.contains(command)
}
