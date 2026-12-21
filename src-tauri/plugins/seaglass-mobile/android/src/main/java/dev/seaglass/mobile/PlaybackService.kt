package dev.seaglass.mobile

import android.app.PendingIntent
import android.content.Intent
import android.os.Bundle
import android.os.Handler
import android.os.Looper
import android.os.SystemClock
import androidx.annotation.OptIn
import androidx.media3.common.ForwardingPlayer
import androidx.media3.common.MediaItem
import androidx.media3.common.Player
import androidx.media3.common.util.UnstableApi
import androidx.media3.exoplayer.ExoPlayer
import androidx.media3.session.CommandButton
import androidx.media3.session.LibraryResult
import androidx.media3.session.MediaLibraryService
import androidx.media3.session.MediaSession
import androidx.media3.session.SessionCommand
import androidx.media3.session.SessionError
import androidx.media3.session.SessionResult
import com.google.common.collect.ImmutableList
import com.google.common.util.concurrent.Futures
import com.google.common.util.concurrent.ListenableFuture

/**
 * Playback service (gitea#24): keeps the app alive with the screen off and publishes the media
 * session (notification, lock screen, Bluetooth keys). The player belongs to `Playback`.
 *
 * A library service since #204: Android Auto only lists media apps that can be browsed. The
 * library comes from Rust (`CarLibrary`), for the callers `CarCallers` allows only (GitHub
 * #245): the service is exported. Android Auto may bind the service in a process
 * where the app was never opened, without Rust: the session then has an `OfflinePlayer`
 * that says so, replaced by the real player when the engine starts (`attachPlayer`).
 */
@OptIn(UnstableApi::class)
class PlaybackService : MediaLibraryService() {
    companion object {
        const val SHUFFLE = "dev.seaglass.SHUFFLE"
        const val REPEAT = "dev.seaglass.REPEAT"

        /**
         * How long the service stays in the foreground after a pause (gitea#247), as Media3 does
         * since 1.6.
         */
        private const val PAUSED_HOLD_MS = 10 * 60_000L

        /** Running service, to refresh the buttons when Rust changes their state. */
        var current: PlaybackService? = null
            private set
    }

    private var session: MediaLibrarySession? = null

    /** The session's image loader: the widget reuses the artwork it already loaded (gitea#329). */
    internal val bitmapLoader get() = session?.bitmapLoader

    private val main = Handler(Looper.getMainLooper())

    /** End of the foreground hold (`SystemClock.elapsedRealtime`), 0: never played. */
    private var holdUntil = 0L

    /** Hold elapsed: the notification goes back to a plain notification. */
    private val endHold = Runnable {
        session?.let { onUpdateNotification(it, false) }
    }

    /**
     * Every notification update goes through here, with what Media3 decided: foreground
     * during playback only. On pause, it therefore handed the service back to the
     * background; with the app not visible, Android stopped it a minute later ("app
     * idle"), the media session was destroyed and the next press on the headphones
     * reached nowhere (gitea#247). So the service stays in the foreground for
     * `PAUSED_HOLD_MS` after the last playback, as long as a track is loaded.
     */
    override fun onUpdateNotification(session: MediaSession, startInForegroundRequired: Boolean) {
        val now = SystemClock.elapsedRealtime()
        main.removeCallbacks(endHold)
        if (startInForegroundRequired) holdUntil = now + PAUSED_HOLD_MS
        val hold = !startInForegroundRequired && now < holdUntil && resumable(session.player)
        if (hold) main.postDelayed(endHold, holdUntil - now)
        super.onUpdateNotification(session, startInForegroundRequired || hold)
    }

    /** A track is loaded and ready: same states in which Media3 keeps the foreground. */
    private fun resumable(player: Player): Boolean = player.mediaItemCount > 0 &&
        (player.playbackState == Player.STATE_READY || player.playbackState == Player.STATE_BUFFERING)

    override fun onCreate() {
        super.onCreate()
        val remote = Playback.remote
        val player = remote ?: OfflinePlayer(getString(R.string.car_open_phone))
        val created = MediaLibrarySession.Builder(this, player, callback)
            .setSessionActivity(nowPlayingIntent())
            .setCustomLayout(layout())
            .build()
        session = created
        current = this
        // No controller connects at startup: the session is added here so that the
        // notification shows up as soon as playback starts.
        addSession(created)
        // Restarted by the system without a player (process recreated): nothing to play.
        // A binding (Android Auto) keeps the service and its session alive regardless.
        if (remote == null) stopSelf()
    }

    /** The engine started after the session (#204): the car now controls the real player. */
    fun attachPlayer(player: RemotePlayer) {
        val s = session ?: return
        if (s.player !== player) {
            val previous = s.player
            s.player = player
            if (previous is OfflinePlayer) previous.release()
            if (Playback.isSessionAttached()) notifyLibraryChanged(CarLibrary.ROOT)
        }
    }

    /** Tells connected car browsers to reload `parentId` (#204). */
    fun notifyLibraryChanged(parentId: String) {
        CarLibrary.clearKnown()
        val s = session ?: return
        if (parentId == CarLibrary.ROOT) {
            s.notifyChildrenChanged(CarLibrary.ROOT, 1, null)
            s.notifyChildrenChanged(CarLibrary.PINS, Int.MAX_VALUE, null)
        } else {
            s.notifyChildrenChanged(parentId, Int.MAX_VALUE, null)
        }
    }

    /** Shuffle or repeat changed (from the app or the notification). */
    fun refreshLayout() {
        session?.setCustomLayout(layout())
    }

    /**
     * Tap on the notification (gitea#163): `NowPlayingActivity` relays the request to Rust then
     * brings the app to the foreground, which opens on "Now playing".
     */
    private fun nowPlayingIntent(): PendingIntent = PendingIntent.getActivity(
        this,
        0,
        Intent(this, NowPlayingActivity::class.java),
        PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT,
    )

    /** Shuffle and repeat buttons (gitea#163), state and labels coming from Rust. */
    private fun layout(): List<CommandButton> {
        val modes = Playback.modes
        val shuffle = CommandButton.Builder(
            if (modes.shuffle) CommandButton.ICON_SHUFFLE_ON else CommandButton.ICON_SHUFFLE_OFF,
        )
            .setDisplayName(modes.shuffleLabel)
            .setSessionCommand(SessionCommand(SHUFFLE, Bundle.EMPTY))
            .build()
        val repeat = CommandButton.Builder(
            when (modes.repeat) {
                "one" -> CommandButton.ICON_REPEAT_ONE
                "all" -> CommandButton.ICON_REPEAT_ALL
                else -> CommandButton.ICON_REPEAT_OFF
            },
        )
            .setDisplayName(modes.repeatLabel)
            .setSessionCommand(SessionCommand(REPEAT, Bundle.EMPTY))
            .build()
        return listOf(shuffle, repeat)
    }

    private val callback = object : MediaLibrarySession.Callback {
        override fun onConnect(
            session: MediaSession,
            controller: MediaSession.ControllerInfo,
        ): MediaSession.ConnectionResult {
            // The library and "start a pin" (`COMMAND_SET_MEDIA_ITEM`) only for the callers
            // `CarCallers` lets through (#245).
            val library = CarCallers.allowed(this@PlaybackService, controller)
            val granted = if (library) {
                MediaSession.ConnectionResult.DEFAULT_SESSION_AND_LIBRARY_COMMANDS
            } else {
                MediaSession.ConnectionResult.DEFAULT_SESSION_COMMANDS
            }
            val commands = granted.buildUpon()
                .add(SessionCommand(SHUFFLE, Bundle.EMPTY))
                .add(SessionCommand(REPEAT, Bundle.EMPTY))
                .build()
            // Playback stays open to every controller (gitea#145, Buds and lock screen): only the
            // commands that none of them needs to use are removed (gitea#254).
            val player = MediaSession.ConnectionResult.DEFAULT_PLAYER_COMMANDS.buildUpon()
                .removeAll(*RemotePlayer.BLOCKED)
                .apply { if (!library) remove(Player.COMMAND_SET_MEDIA_ITEM) }
                .build()
            // Both sets are given in full: the builder starts empty (#259).
            return MediaSession.ConnectionResult.AcceptedResultBuilder()
                .setAvailableSessionCommands(commands)
                .setAvailablePlayerCommands(player)
                .build()
        }

        // Like the other buttons: Rust decides the next state and sends it back.
        override fun onCustomCommand(
            session: MediaSession,
            controller: MediaSession.ControllerInfo,
            customCommand: SessionCommand,
            args: Bundle,
        ): ListenableFuture<SessionResult> {
            val result = when (customCommand.customAction) {
                SHUFFLE -> {
                    Playback.command("shuffle")
                    SessionResult.RESULT_SUCCESS
                }
                REPEAT -> {
                    Playback.command("repeat")
                    SessionResult.RESULT_SUCCESS
                }
                else -> SessionResult.RESULT_ERROR_NOT_SUPPORTED
            }
            return Futures.immediateFuture(SessionResult(result))
        }

        // The library callbacks check the caller again (#245): Media3 already refuses
        // them to a controller without the library commands, this does not rely on it.
        override fun onGetLibraryRoot(
            session: MediaLibrarySession,
            browser: MediaSession.ControllerInfo,
            params: LibraryParams?,
        ): ListenableFuture<LibraryResult<MediaItem>> = Futures.immediateFuture(
            if (CarCallers.allowed(this@PlaybackService, browser)) {
                LibraryResult.ofItem(CarLibrary.root(), CarLibrary.rootParams())
            } else {
                LibraryResult.ofError(SessionError.ERROR_PERMISSION_DENIED)
            },
        )

        override fun onGetChildren(
            session: MediaLibrarySession,
            browser: MediaSession.ControllerInfo,
            parentId: String,
            page: Int,
            pageSize: Int,
            params: LibraryParams?,
        ): ListenableFuture<LibraryResult<ImmutableList<MediaItem>>> =
            if (CarCallers.allowed(this@PlaybackService, browser)) {
                CarLibrary.children(this@PlaybackService, parentId, page, pageSize)
            } else {
                Futures.immediateFuture(LibraryResult.ofError(SessionError.ERROR_PERMISSION_DENIED))
            }

        override fun onGetItem(
            session: MediaLibrarySession,
            browser: MediaSession.ControllerInfo,
            mediaId: String,
        ): ListenableFuture<LibraryResult<MediaItem>> = Futures.immediateFuture(
            if (CarCallers.allowed(this@PlaybackService, browser)) {
                CarLibrary.item(mediaId)
            } else {
                LibraryResult.ofError(SessionError.ERROR_PERMISSION_DENIED)
            },
        )

        /**
         * An entry chosen in the car (`playFromMediaId`, #204): Rust plays it through the
         * engine. The items handed back to the session are ignored by `RemotePlayer`, and the
         * `play` that follows is swallowed (`carSelected`): it would first resume the old track.
         */
        override fun onSetMediaItems(
            mediaSession: MediaSession,
            controller: MediaSession.ControllerInfo,
            mediaItems: MutableList<MediaItem>,
            startIndex: Int,
            startPositionMs: Long,
        ): ListenableFuture<MediaSession.MediaItemsWithStartPosition> {
            if (!CarCallers.allowed(this@PlaybackService, controller)) {
                return Futures.immediateFailedFuture(SecurityException("caller not allowed"))
            }
            val chosen = mediaItems.getOrNull(startIndex.coerceAtLeast(0))
                ?: return Futures.immediateFailedFuture(UnsupportedOperationException("nothing to play"))
            return CarLibrary.play(this@PlaybackService, chosen.mediaId, mediaItems, startIndex)
        }

        /**
         * Play without a loaded track: since `COMMAND_SET_MEDIA_ITEM` is granted (#204),
         * Media3 asks here first. Nothing to set: Rust resumes its own queue on `play`, which
         * Media3 sends right after.
         */
        override fun onPlaybackResumption(
            mediaSession: MediaSession,
            controller: MediaSession.ControllerInfo,
            isForPlayback: Boolean,
        ): ListenableFuture<MediaSession.MediaItemsWithStartPosition> = Futures.immediateFuture(
            MediaSession.MediaItemsWithStartPosition(emptyList(), 0, 0L),
        )
    }

    override fun onGetSession(controllerInfo: MediaSession.ControllerInfo): MediaLibrarySession? = session

    /** App swiped away from recents: the service is only kept if music is playing. */
    override fun onTaskRemoved(rootIntent: Intent?) {
        val player = session?.player
        if (player == null || !player.playWhenReady || player.mediaItemCount == 0) stopSelf()
    }

    override fun onDestroy() {
        main.removeCallbacks(endHold)
        CarLibrary.cancelAll()
        if (current === this) current = null
        session?.let { s ->
            val player = s.player
            s.release()
            if (player is OfflinePlayer) player.release()
        }
        session = null
        super.onDestroy()
    }
}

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
        listeners.add(listener)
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
     * State received from Rust (`sessionModes`, main thread). The session does not reread the
     * getters: it takes the value from the events. ExoPlayer only emits them for its own
     * repeat ("repeat the track"), before Rust sends the state back: that one comes after.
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
