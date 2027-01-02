package dev.seaglass.mobile

import android.app.PendingIntent
import android.content.Intent
import android.os.Bundle
import android.os.Handler
import android.os.Looper
import android.os.SystemClock
import androidx.annotation.OptIn
import androidx.media3.common.MediaItem
import androidx.media3.common.Player
import androidx.media3.common.util.UnstableApi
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

    /**
     * Play would go on with something. An idle player counts as long as it holds an entry
     * (#458): that is what a lost connection, or a pause while a track loads, leaves there
     * (`interrupt` in `Playback`).
     */
    private fun resumable(player: Player): Boolean =
        player.mediaItemCount > 0 && player.playbackState != Player.STATE_ENDED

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
        Playback.refreshWidget()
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

    /** Tells connected car browsers to reload `parentId` (#204, #549). */
    fun notifyLibraryChanged(parentId: String) {
        CarLibrary.clearParent(parentId)
        val s = session ?: return
        if (parentId == CarLibrary.ROOT) {
            s.notifyChildrenChanged(CarLibrary.ROOT, 3, null)
            s.notifyChildrenChanged(CarLibrary.PINS, Int.MAX_VALUE, null)
            s.notifyChildrenChanged(CarLibrary.MIXES, Int.MAX_VALUE, null)
            s.notifyChildrenChanged(CarLibrary.RECENT, Int.MAX_VALUE, null)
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

        override fun onSearch(
            session: MediaLibrarySession,
            browser: MediaSession.ControllerInfo,
            query: String,
            params: LibraryParams?,
        ): ListenableFuture<LibraryResult<Void>> =
            if (CarCallers.allowed(this@PlaybackService, browser)) {
                CarLibrary.search(this@PlaybackService, session, browser, query, params)
            } else {
                Futures.immediateFuture(LibraryResult.ofError(SessionError.ERROR_PERMISSION_DENIED))
            }

        override fun onGetSearchResult(
            session: MediaLibrarySession,
            browser: MediaSession.ControllerInfo,
            query: String,
            page: Int,
            pageSize: Int,
            params: LibraryParams?,
        ): ListenableFuture<LibraryResult<ImmutableList<MediaItem>>> =
            if (CarCallers.allowed(this@PlaybackService, browser)) {
                CarLibrary.searchResult(query, page, pageSize)
            } else {
                Futures.immediateFuture(LibraryResult.ofError(SessionError.ERROR_PERMISSION_DENIED))
            }

        /**
         * An entry chosen in the car (`playFromMediaId`, #204) or a voice search query
         * (`playFromSearch`, #549): Rust plays it through the engine. The items handed back to
         * the session are ignored by `RemotePlayer`, and the `play` that follows is swallowed
         * (`carSelected`): it would first resume the old track.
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
            return if (chosen.mediaId.isEmpty()) {
                CarLibrary.playSearch(
                    this@PlaybackService,
                    chosen.requestMetadata.searchQuery.orEmpty(),
                    mediaItems,
                    startIndex,
                )
            } else {
                CarLibrary.play(this@PlaybackService, chosen.mediaId, mediaItems, startIndex)
            }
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
        Playback.refreshWidget()
        session?.let { s ->
            val player = s.player
            s.release()
            if (player is OfflinePlayer) player.release()
        }
        session = null
        super.onDestroy()
    }
}
