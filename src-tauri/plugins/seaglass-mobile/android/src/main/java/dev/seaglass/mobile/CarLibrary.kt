package dev.seaglass.mobile

import android.content.ContentResolver
import android.content.Context
import android.net.Uri
import android.os.Bundle
import android.os.Handler
import android.os.Looper
import android.util.Log
import androidx.annotation.OptIn
import androidx.media3.common.MediaItem
import androidx.media3.common.MediaMetadata
import androidx.media3.common.PlaybackException
import androidx.media3.common.Player
import androidx.media3.common.SimpleBasePlayer
import androidx.media3.common.util.UnstableApi
import androidx.media3.session.LibraryResult
import androidx.media3.session.MediaConstants
import androidx.media3.session.MediaLibraryService
import androidx.media3.session.MediaSession
import androidx.media3.session.SessionError
import app.tauri.plugin.JSObject
import com.google.common.collect.ImmutableList
import com.google.common.util.concurrent.Futures
import com.google.common.util.concurrent.ListenableFuture
import com.google.common.util.concurrent.SettableFuture
import org.json.JSONObject

/**
 * Android Auto's library (#204, #549), as Rust serves it (`integrations/car/`). Kotlin only
 * translates: a request goes to Rust through the session's actions (`browse`, `carPlay`,
 * `carSearch`, `carPlaySearch`) and the answer comes back through `Bridge` (`browseResult`,
 * `carPlayResult`, `carSearchResult`), which completes the future kept here.
 *
 * Rust only runs once the activity has started it (`Rust.onCreate`): without the session's
 * channel, every request answers "Open Seaglass on your phone".
 */
@OptIn(UnstableApi::class)
internal object CarLibrary {
    const val ROOT = "root"
    const val PINS = "pins"
    const val MIXES = "mixes"
    const val RECENT = "recent"

    private const val TAG = "SeaglassPlayback"

    /** A list or search is read from TIDAL: a slow network must not leave the car waiting. */
    private const val TIMEOUT_MS = 20_000L

    /** Items already sent, for `onGetItem`: the car asks again by id. */
    private const val KNOWN_MAX = 1_000

    /** Lists kept for their next pages: the tabs and the last containers opened. */
    private const val LISTS_MAX = 6

    /** Recent search results kept for `onGetSearchResult` paging. */
    private const val SEARCH_MAX = 4

    private class PendingBrowse(
        val future: SettableFuture<LibraryResult<ImmutableList<MediaItem>>>,
        val timeout: Runnable,
        val parent: String,
        val page: Int,
        val pageSize: Int,
        /** `generation` when it was asked for. */
        val generation: Int,
        /** Per-parent generation when it was asked for (#549). */
        val parentGeneration: Int,
    )

    private class PendingPlay(
        val future: SettableFuture<MediaSession.MediaItemsWithStartPosition>,
        val timeout: Runnable,
        val items: List<MediaItem>,
        val startIndex: Int,
    )

    private class PendingSearch(
        val future: SettableFuture<LibraryResult<Void>>,
        val timeout: Runnable,
        val session: MediaLibraryService.MediaLibrarySession,
        val browser: MediaSession.ControllerInfo,
        val query: String,
        val params: MediaLibraryService.LibraryParams?,
        val generation: Int,
    )

    private val main = Handler(Looper.getMainLooper())

    private var next = 0L

    /** Raised by `clearKnown`: an answer asked for before it is not kept (#537). */
    private var generation = 0
    /** Raised per parent by `clearParent` so targeted updates do not wipe search or other lists. */
    private val parentGenerations = HashMap<String, Int>()
    private val pendingBrowse = HashMap<String, PendingBrowse>()
    private val pendingPlay = HashMap<String, PendingPlay>()
    private val pendingSearch = HashMap<String, PendingSearch>()
    private val known = object : LinkedHashMap<String, MediaItem>(64, 0.75f, true) {
        override fun removeEldestEntry(eldest: MutableMap.MutableEntry<String, MediaItem>?) =
            size > KNOWN_MAX
    }

    /** Last list received for each parent, whole: its next pages come from here. */
    private val lists = object : LinkedHashMap<String, List<MediaItem>>(8, 0.75f, true) {
        override fun removeEldestEntry(eldest: MutableMap.MutableEntry<String, List<MediaItem>>?) =
            size > LISTS_MAX
    }

    /** Last search results by normalized query, for `onGetSearchResult`. */
    private val searchResults = object : LinkedHashMap<String, List<MediaItem>>(8, 0.75f, true) {
        override fun removeEldestEntry(eldest: MutableMap.MutableEntry<String, List<MediaItem>>?) =
            size > SEARCH_MAX
    }

    /**
     * Content-style and search hints so Android Auto renders tabs and items as lists and
     * enables the search bar / voice search.
     */
    fun rootParams(): MediaLibraryService.LibraryParams {
        val extras = Bundle().apply {
            putBoolean("android.media.browse.CONTENT_STYLE_SUPPORTED", true)
            putBoolean("android.media.browse.SEARCH_SUPPORTED", true)
            putInt(
                MediaConstants.EXTRAS_KEY_CONTENT_STYLE_BROWSABLE,
                MediaConstants.EXTRAS_VALUE_CONTENT_STYLE_LIST_ITEM,
            )
            putInt(
                MediaConstants.EXTRAS_KEY_CONTENT_STYLE_PLAYABLE,
                MediaConstants.EXTRAS_VALUE_CONTENT_STYLE_LIST_ITEM,
            )
        }
        return MediaLibraryService.LibraryParams.Builder().setExtras(extras).build()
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

    /**
     * Children of `parent`, sliced to the requested page. The first page asks Rust, the next
     * ones are cut from the same list (#458): asking again would read a list from TIDAL once
     * per page, and a list changed meanwhile would skip or repeat tracks.
     */
    fun children(
        context: Context,
        parent: String,
        page: Int,
        pageSize: Int,
    ): ListenableFuture<LibraryResult<ImmutableList<MediaItem>>> {
        val appContext = context.applicationContext
        val list = synchronized(this) {
            if (page > 0) {
                lists[parent]
            } else {
                lists.remove(parent)
                null
            }
        }
        if (list != null) {
            return Futures.immediateFuture(LibraryResult.ofItemList(slice(list, page, pageSize), null))
        }
        val future = SettableFuture.create<LibraryResult<ImmutableList<MediaItem>>>()
        lateinit var request: String
        val timeout = Runnable {
            synchronized(this) { pendingBrowse.remove(request) }?.future?.set(
                LibraryResult.ofError(
                    SessionError(SessionError.ERROR_IO, appContext.getString(R.string.car_unavailable)),
                ),
            )
        }
        synchronized(this) {
            next += 1
            request = next.toString()
            pendingBrowse[request] = PendingBrowse(
                future,
                timeout,
                parent,
                page,
                pageSize,
                generation,
                parentGenerations[parent] ?: 0,
            )
        }
        val action = JSObject()
        action.put("command", "browse")
        action.put("request", request)
        action.put("parent", parent)
        main.postDelayed(timeout, TIMEOUT_MS)
        if (!Playback.sendAction(action)) {
            main.removeCallbacks(timeout)
            synchronized(this) { pendingBrowse.remove(request) }
            return Futures.immediateFuture(LibraryResult.ofError(openPhone(appContext)))
        }
        return future
    }

    /**
     * Answer of Rust (`browseResult`), on the calling thread. The request is already taken off
     * the pending ones and its timeout cancelled: a malformed answer must still complete the
     * car's future, with an error, or the car would wait for good (#249).
     */
    fun complete(appContext: Context, args: JSONObject) {
        val request = args.optString("request")
        val entry = synchronized(this) { pendingBrowse.remove(request) } ?: return
        main.removeCallbacks(entry.timeout)
        val result = parseItemsResult(appContext, args) { items ->
            synchronized(this) {
                if (entry.generation == generation) {
                    items.forEach { known[it.mediaId] = it }
                    if (entry.parentGeneration == (parentGenerations[entry.parent] ?: 0)) {
                        lists[entry.parent] = items
                    }
                }
            }
            LibraryResult.ofItemList(slice(items, entry.page, entry.pageSize), null)
        }
        entry.future.set(result)
    }

    /**
     * Starts a search for `query` (#549). Rust answers via `Bridge.carSearchResult`, which
     * stores the items and notifies the car via `notifySearchResultChanged`.
     */
    fun search(
        context: Context,
        session: MediaLibraryService.MediaLibrarySession,
        browser: MediaSession.ControllerInfo,
        query: String,
        params: MediaLibraryService.LibraryParams?,
    ): ListenableFuture<LibraryResult<Void>> {
        val appContext = context.applicationContext
        val key = query.trim().lowercase()
        if (key.isEmpty()) {
            synchronized(this) { searchResults[key] = emptyList() }
            Playback.onMain { session.notifySearchResultChanged(browser, query, 0, params) }
            return Futures.immediateFuture(LibraryResult.ofVoid(params))
        }
        val future = SettableFuture.create<LibraryResult<Void>>()
        lateinit var request: String
        val timeout = Runnable {
            val entry = synchronized(this) { pendingSearch.remove(request) } ?: return@Runnable
            entry.session.notifySearchResultChanged(entry.browser, entry.query, 0, entry.params)
            entry.future.set(
                LibraryResult.ofError(
                    SessionError(SessionError.ERROR_IO, appContext.getString(R.string.car_unavailable)),
                ),
            )
        }
        synchronized(this) {
            next += 1
            request = next.toString()
            pendingSearch[request] = PendingSearch(future, timeout, session, browser, query, params, generation)
        }
        val action = JSObject()
        action.put("command", "carSearch")
        action.put("request", request)
        action.put("query", query)
        main.postDelayed(timeout, TIMEOUT_MS)
        if (!Playback.sendAction(action)) {
            main.removeCallbacks(timeout)
            synchronized(this) { pendingSearch.remove(request) }
            Playback.onMain { session.notifySearchResultChanged(browser, query, 0, params) }
            return Futures.immediateFuture(LibraryResult.ofError(openPhone(appContext)))
        }
        return future
    }

    /** Answer of Rust (`carSearchResult`). */
    fun completeSearch(appContext: Context, args: JSONObject) {
        val request = args.optString("request")
        val entry = synchronized(this) { pendingSearch.remove(request) } ?: return
        main.removeCallbacks(entry.timeout)
        val key = entry.query.trim().lowercase()
        var count = 0
        val result: LibraryResult<Void> = try {
            if (!args.isNull("error")) {
                val code = errorCode(args.optString("code", ""))
                LibraryResult.ofError(SessionError(code, args.getString("error")))
            } else {
                val list = args.getJSONArray("items")
                val items = (0 until list.length()).map { item(appContext, list.getJSONObject(it)) }
                count = items.size
                synchronized(this) {
                    if (entry.generation == generation) {
                        items.forEach { known[it.mediaId] = it }
                        searchResults[key] = items
                    }
                }
                LibraryResult.ofVoid(entry.params)
            }
        } catch (e: Exception) {
            Log.w(TAG, "malformed car search answer", e)
            LibraryResult.ofError(SessionError.ERROR_UNKNOWN)
        }
        Playback.onMain {
            entry.session.notifySearchResultChanged(entry.browser, entry.query, count, entry.params)
            entry.future.set(result)
        }
    }

    /** Returns the cached search results for `query`, sliced to the requested page. */
    fun searchResult(
        query: String,
        page: Int,
        pageSize: Int,
    ): ListenableFuture<LibraryResult<ImmutableList<MediaItem>>> {
        val items = synchronized(this) { searchResults[query.trim().lowercase()] } ?: emptyList()
        return Futures.immediateFuture(LibraryResult.ofItemList(slice(items, page, pageSize), null))
    }

    /** An item the car already received (`onGetItem`). */
    fun item(id: String): LibraryResult<MediaItem> {
        if (id == ROOT) return LibraryResult.ofItem(root(), null)
        val item = synchronized(this) { known[id] }
        return if (item != null) LibraryResult.ofItem(item, null) else LibraryResult.ofError(SessionError.ERROR_BAD_VALUE)
    }

    /** An entry chosen in the car: Rust plays it (its list, from that track). */
    fun play(
        context: Context,
        id: String,
        mediaItems: List<MediaItem>,
        startIndex: Int,
    ): ListenableFuture<MediaSession.MediaItemsWithStartPosition> =
        sendPlayAction(context, mediaItems, startIndex) { request ->
            put("command", "carPlay")
            put("request", request)
            put("id", id)
        }

    /** Voice search playback ("Play X on Seaglass", #549). */
    fun playSearch(
        context: Context,
        query: String,
        mediaItems: List<MediaItem>,
        startIndex: Int,
    ): ListenableFuture<MediaSession.MediaItemsWithStartPosition> =
        sendPlayAction(context, mediaItems, startIndex) { request ->
            put("command", "carPlaySearch")
            put("request", request)
            put("query", query)
        }

    private fun sendPlayAction(
        context: Context,
        mediaItems: List<MediaItem>,
        startIndex: Int,
        fill: JSObject.(String) -> Unit,
    ): ListenableFuture<MediaSession.MediaItemsWithStartPosition> {
        val appContext = context.applicationContext
        val future = SettableFuture.create<MediaSession.MediaItemsWithStartPosition>()
        lateinit var request: String
        val timeout = Runnable {
            synchronized(this) { pendingPlay.remove(request) }?.future?.setException(
                IllegalStateException(appContext.getString(R.string.car_unavailable)),
            )
        }
        synchronized(this) {
            next += 1
            request = next.toString()
            pendingPlay[request] = PendingPlay(future, timeout, mediaItems, startIndex.coerceAtLeast(0))
        }
        val action = JSObject()
        action.fill(request)
        main.postDelayed(timeout, TIMEOUT_MS)
        if (!Playback.sendAction(action)) {
            main.removeCallbacks(timeout)
            synchronized(this) { pendingPlay.remove(request) }
            return Futures.immediateFailedFuture(
                UnsupportedOperationException(appContext.getString(R.string.car_open_phone)),
            )
        }
        return future
    }

    /**
     * Answer of Rust (`carPlayResult`), hopping to the main thread before completing Media3.
     * Only `"ok": true` is a success: an answer with neither field is an error too.
     */
    fun completePlay(args: JSONObject) {
        val request = args.optString("request")
        val entry = synchronized(this) { pendingPlay.remove(request) } ?: return
        main.removeCallbacks(entry.timeout)
        val error = when {
            !args.isNull("error") -> args.optString("error", "unknown error")
            args.optBoolean("ok", false) -> null
            else -> {
                Log.w(TAG, "malformed car play answer")
                "malformed answer"
            }
        }
        Playback.onMain {
            if (error != null) {
                entry.future.setException(IllegalStateException(error))
            } else {
                Playback.remote?.carSelected()
                entry.future.set(MediaSession.MediaItemsWithStartPosition(entry.items, entry.startIndex, 0L))
            }
        }
    }

    /** Drops cached pages for a single parent, keeping search and unrelated lists intact (#549). */
    fun clearParent(parentId: String) {
        if (parentId == ROOT) {
            clearKnown()
            return
        }
        synchronized(this) {
            lists.remove(parentId)
            parentGenerations[parentId] = (parentGenerations[parentId] ?: 0) + 1
        }
    }

    fun clearKnown() {
        synchronized(this) {
            generation += 1
            parentGenerations.clear()
            known.clear()
            lists.clear()
            searchResults.clear()
        }
    }

    /** Cancels pending browse/search/play requests when the service is destroyed. */
    fun cancelAll() {
        val browses: List<PendingBrowse>
        val searches: List<PendingSearch>
        val plays: List<PendingPlay>
        synchronized(this) {
            browses = pendingBrowse.values.toList()
            pendingBrowse.clear()
            searches = pendingSearch.values.toList()
            pendingSearch.clear()
            plays = pendingPlay.values.toList()
            pendingPlay.clear()
            lists.clear()
            searchResults.clear()
        }
        for (entry in browses) {
            main.removeCallbacks(entry.timeout)
            entry.future.set(LibraryResult.ofError(SessionError.ERROR_SESSION_DISCONNECTED))
        }
        for (entry in searches) {
            main.removeCallbacks(entry.timeout)
            entry.future.set(LibraryResult.ofError(SessionError.ERROR_SESSION_DISCONNECTED))
        }
        for (entry in plays) {
            main.removeCallbacks(entry.timeout)
            entry.future.setException(IllegalStateException("service stopped"))
        }
    }

    fun openPhone(context: Context) =
        SessionError(SessionError.ERROR_SESSION_SETUP_REQUIRED, context.getString(R.string.car_open_phone))

    private fun parseItemsResult(
        appContext: Context,
        args: JSONObject,
        onItems: (List<MediaItem>) -> LibraryResult<ImmutableList<MediaItem>>,
    ): LibraryResult<ImmutableList<MediaItem>> = try {
        if (!args.isNull("error")) {
            val code = errorCode(args.optString("code", ""))
            LibraryResult.ofError(SessionError(code, args.getString("error")))
        } else {
            val list = args.getJSONArray("items")
            val items = (0 until list.length()).map { item(appContext, list.getJSONObject(it)) }
            onItems(items)
        }
    } catch (e: Exception) {
        // Any failure answers the car (#268): its timeout was cancelled above.
        Log.w(TAG, "malformed car library answer", e)
        LibraryResult.ofError(SessionError.ERROR_UNKNOWN)
    }

    private fun slice(items: List<MediaItem>, page: Int, pageSize: Int): List<MediaItem> {
        if (page < 0 || pageSize <= 0 || items.isEmpty()) return emptyList()
        val from = page.toLong() * pageSize.toLong()
        if (from >= items.size) return emptyList()
        val to = minOf(items.size.toLong(), from + pageSize.toLong()).toInt()
        return items.subList(from.toInt(), to)
    }

    private fun errorCode(code: String): Int = when (code) {
        "auth" -> SessionError.ERROR_SESSION_AUTHENTICATION_EXPIRED
        "io" -> SessionError.ERROR_IO
        "badValue" -> SessionError.ERROR_BAD_VALUE
        else -> SessionError.ERROR_UNKNOWN
    }

    private fun item(appContext: Context, o: JSONObject): MediaItem {
        val browsable = o.optBoolean("browsable", false)
        val kind = o.optString("kind", "")
        val mediaType = when (kind) {
            "tabPins", "tab" -> MediaMetadata.MEDIA_TYPE_FOLDER_PLAYLISTS
            "tabMixes" -> MediaMetadata.MEDIA_TYPE_FOLDER_MIXED
            "tabRecent" -> MediaMetadata.MEDIA_TYPE_FOLDER_ALBUMS
            "pin", "playlist", "mix" -> MediaMetadata.MEDIA_TYPE_PLAYLIST
            "album" -> MediaMetadata.MEDIA_TYPE_ALBUM
            "artist" -> MediaMetadata.MEDIA_TYPE_ARTIST
            "shuffle", "track" -> MediaMetadata.MEDIA_TYPE_MUSIC
            else -> if (browsable) MediaMetadata.MEDIA_TYPE_PLAYLIST else MediaMetadata.MEDIA_TYPE_MUSIC
        }
        val meta = MediaMetadata.Builder()
            .setTitle(o.getString("title"))
            .setIsBrowsable(browsable)
            .setIsPlayable(o.optBoolean("playable", false))
            .setMediaType(mediaType)
        if (!o.isNull("subtitle")) {
            val subtitle = o.getString("subtitle")
            meta.setArtist(subtitle).setSubtitle(subtitle)
        }
        if (!o.isNull("album")) meta.setAlbumTitle(o.getString("album"))
        if (!o.isNull("group")) {
            val extras = Bundle().apply {
                putString(MediaConstants.EXTRAS_KEY_CONTENT_STYLE_GROUP_TITLE, o.getString("group"))
            }
            meta.setExtras(extras)
        }
        val artwork = when {
            !o.isNull("artworkUrl") -> Uri.parse(o.getString("artworkUrl"))
            kind == "tabPins" || kind == "tab" -> resourceUri(appContext, R.drawable.car_tab_pins)
            kind == "tabMixes" -> resourceUri(appContext, R.drawable.car_tab_mixes)
            kind == "tabRecent" -> resourceUri(appContext, R.drawable.car_tab_recent)
            kind == "shuffle" -> resourceUri(appContext, R.drawable.car_shuffle)
            else -> null
        }
        if (artwork != null) meta.setArtworkUri(artwork)
        return MediaItem.Builder().setMediaId(o.getString("id")).setMediaMetadata(meta.build()).build()
    }

    private fun resourceUri(context: Context, resId: Int): Uri = Uri.Builder()
        .scheme(ContentResolver.SCHEME_ANDROID_RESOURCE)
        .authority(context.packageName)
        .appendPath(resId.toString())
        .build()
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
