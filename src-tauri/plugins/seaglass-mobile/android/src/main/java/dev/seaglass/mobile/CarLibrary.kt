package dev.seaglass.mobile

import android.content.Context
import android.net.Uri
import android.os.Handler
import android.os.Looper
import androidx.annotation.OptIn
import androidx.media3.common.MediaItem
import androidx.media3.common.MediaMetadata
import androidx.media3.common.PlaybackException
import androidx.media3.common.Player
import androidx.media3.common.SimpleBasePlayer
import androidx.media3.common.util.UnstableApi
import androidx.media3.session.LibraryResult
import androidx.media3.session.SessionError
import app.tauri.plugin.JSObject
import com.google.common.collect.ImmutableList
import com.google.common.util.concurrent.Futures
import com.google.common.util.concurrent.ListenableFuture
import com.google.common.util.concurrent.SettableFuture
import org.json.JSONObject

/**
 * Android Auto's library (#204), as Rust serves it (`integrations/car.rs`). Kotlin only
 * translates: a request goes to Rust through the session's actions (`browse`, `carPlay`)
 * and the answer comes back through `Bridge.browseResult`, which completes the future kept
 * here.
 *
 * Rust only runs once the activity has started it (`Rust.onCreate`): without the session's
 * channel, every request answers "Open Seaglass on your phone".
 */
@OptIn(UnstableApi::class)
internal object CarLibrary {
    const val ROOT = "root"

    /** A pin's list is read from TIDAL: a slow network must not leave the car waiting. */
    private const val TIMEOUT_MS = 20_000L

    /** Items already sent, for `onGetItem`: the car asks again by id. */
    private const val KNOWN_MAX = 1_000

    private val main = Handler(Looper.getMainLooper())

    private var next = 0L
    private val pending = HashMap<String, SettableFuture<LibraryResult<ImmutableList<MediaItem>>>>()
    private val known = object : LinkedHashMap<String, MediaItem>(64, 0.75f, true) {
        override fun removeEldestEntry(eldest: MutableMap.MutableEntry<String, MediaItem>?) =
            size > KNOWN_MAX
    }

    /** The root, never shown: its browsable children become Android Auto's tabs. */
    fun root(): MediaItem = MediaItem.Builder()
        .setMediaId(ROOT)
        .setMediaMetadata(
            MediaMetadata.Builder()
                .setTitle("Seaglass")
                .setIsBrowsable(true)
                .setIsPlayable(false)
                .setMediaType(MediaMetadata.MEDIA_TYPE_FOLDER_MIXED)
                .build(),
        )
        .build()

    /** Children of `parent`, asked of Rust. */
    fun children(context: Context, parent: String): ListenableFuture<LibraryResult<ImmutableList<MediaItem>>> {
        val future = SettableFuture.create<LibraryResult<ImmutableList<MediaItem>>>()
        val request = synchronized(this) {
            next += 1
            next.toString().also { pending[it] = future }
        }
        val action = JSObject()
        action.put("command", "browse")
        action.put("request", request)
        action.put("parent", parent)
        if (!Playback.sendAction(action)) {
            synchronized(this) { pending.remove(request) }
            return Futures.immediateFuture(LibraryResult.ofError(openPhone(context)))
        }
        main.postDelayed({
            synchronized(this) { pending.remove(request) }?.set(
                LibraryResult.ofError(
                    SessionError(SessionError.ERROR_IO, context.getString(R.string.car_unavailable)),
                ),
            )
        }, TIMEOUT_MS)
        return future
    }

    /** Answer of Rust (`browseResult`), on the calling thread. */
    fun complete(args: JSONObject) {
        val request = args.getString("request")
        val future = synchronized(this) { pending.remove(request) } ?: return
        if (!args.isNull("error")) {
            future.set(LibraryResult.ofError(SessionError(SessionError.ERROR_UNKNOWN, args.getString("error"))))
            return
        }
        val list = args.getJSONArray("items")
        val items = (0 until list.length()).map { item(list.getJSONObject(it)) }
        synchronized(this) { items.forEach { known[it.mediaId] = it } }
        future.set(LibraryResult.ofItemList(items, null))
    }

    /** An item the car already received (`onGetItem`). */
    fun item(id: String): LibraryResult<MediaItem> {
        if (id == ROOT) return LibraryResult.ofItem(root(), null)
        val item = synchronized(this) { known[id] }
        return if (item != null) LibraryResult.ofItem(item, null) else LibraryResult.ofError(SessionError.ERROR_BAD_VALUE)
    }

    /** An entry chosen in the car: Rust plays it (its list, from that track). */
    fun play(id: String): Boolean {
        val action = JSObject()
        action.put("command", "carPlay")
        action.put("id", id)
        return Playback.sendAction(action)
    }

    fun openPhone(context: Context) =
        SessionError(SessionError.ERROR_SESSION_SETUP_REQUIRED, context.getString(R.string.car_open_phone))

    private fun item(o: JSONObject): MediaItem {
        val browsable = o.optBoolean("browsable", false)
        val meta = MediaMetadata.Builder()
            .setTitle(o.getString("title"))
            .setIsBrowsable(browsable)
            .setIsPlayable(o.optBoolean("playable", false))
            .setMediaType(if (browsable) MediaMetadata.MEDIA_TYPE_PLAYLIST else MediaMetadata.MEDIA_TYPE_MUSIC)
        if (!o.isNull("subtitle")) meta.setArtist(o.getString("subtitle")).setSubtitle(o.getString("subtitle"))
        if (!o.isNull("artworkUrl")) meta.setArtworkUri(Uri.parse(o.getString("artworkUrl")))
        return MediaItem.Builder().setMediaId(o.getString("id")).setMediaMetadata(meta.build()).build()
    }
}

/**
 * Player of a session published before Rust runs (#204): Android Auto bound the service in
 * a process where the app has not been opened. Nothing to play; the error tells the car
 * why. Replaced by `RemotePlayer` as soon as the engine starts.
 */
@OptIn(UnstableApi::class)
internal class OfflinePlayer(message: String) : SimpleBasePlayer(Looper.getMainLooper()) {
    private val state = State.Builder()
        .setAvailableCommands(Player.Commands.Builder().build())
        .setPlaybackState(Player.STATE_IDLE)
        .setPlayerError(PlaybackException(message, null, PlaybackException.ERROR_CODE_UNSPECIFIED))
        .build()

    override fun getState(): State = state
}
