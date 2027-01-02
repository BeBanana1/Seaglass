package dev.seaglass.mobile

import android.app.PendingIntent
import android.appwidget.AppWidgetManager
import android.appwidget.AppWidgetProvider
import android.content.BroadcastReceiver
import android.content.ComponentName
import android.content.Context
import android.content.Intent
import android.graphics.Bitmap
import android.net.Uri
import android.os.SystemClock
import android.util.Log
import android.view.View
import android.widget.RemoteViews
import androidx.annotation.OptIn
import androidx.media3.common.util.UnstableApi
import androidx.media3.datasource.DataSourceBitmapLoader
import java.util.concurrent.LinkedBlockingQueue
import java.util.concurrent.ThreadPoolExecutor
import java.util.concurrent.TimeUnit

/** What the widget shows; `live`: Rust is attached and the service runs, the buttons respond. */
internal data class WidgetState(
    val live: Boolean = false,
    val title: String? = null,
    val artist: String? = null,
    val artwork: Uri? = null,
    val playing: Boolean = false,
) {
    /** A track to show, rather than the invitation to open the app. */
    val known: Boolean get() = live && title != null
}

/**
 * Home screen widget (gitea#329): artwork, title, artist, Previous / Play-pause / Next. The
 * buttons send the same commands as the notification (`Playback.command`, so Rust
 * decides); the artwork and the text open "Now playing".
 *
 * Redrawn only when the displayed state changes (`refresh`, called by `Playback`), never
 * on a timer, and not at all if no widget is placed. Without a plugged-in session (process
 * restarted by the system, app not opened yet), the engine cannot start without the
 * activity, nor can the service once Android stopped it (#419): the widget invites the user
 * to open the app.
 */
class NowPlayingWidget : AppWidgetProvider() {
    override fun onUpdate(context: Context, manager: AppWidgetManager, ids: IntArray) {
        Playback.onMain {
            // Any app can send `APPWIDGET_UPDATE` (#278): a flood redraws at most once a second.
            // A new widget is drawn anyway (`refresh` compares the ids).
            val now = SystemClock.elapsedRealtime()
            val force = now - lastForced >= FORCE_PAUSE_MS
            if (force) lastForced = now
            refresh(context.applicationContext, force)
        }
    }

    companion object {
        private const val TAG = "SeaglassWidget"
        const val ACTION_TOGGLE = "dev.seaglass.widget.TOGGLE"
        const val ACTION_NEXT = "dev.seaglass.widget.NEXT"
        const val ACTION_PREVIOUS = "dev.seaglass.widget.PREVIOUS"

        /** Side of the artwork sent to the launcher, in pixels: enough for 72 dp. */
        private const val COVER_PX = 288

        /** Shortest pause between two redraws forced by `onUpdate`. */
        private const val FORCE_PAUSE_MS = 1_000L

        private var shown: WidgetState? = null
        private var shownIds = IntArray(0)
        private var lastForced = Long.MIN_VALUE / 2
        private var cover: Bitmap? = null
        private var coverUri: Uri? = null

        /** Last artwork that did not load: not asked of the session's loader again. */
        private var failedUri: Uri? = null

        /** Scales the artwork: one at a time, its thread ends when idle. */
        private val scaler by lazy {
            ThreadPoolExecutor(0, 1, 5, TimeUnit.SECONDS, LinkedBlockingQueue())
        }

        /** Main thread. `force`: widget added or system asking for the display again. */
        internal fun refresh(context: Context, force: Boolean = false) {
            val manager = AppWidgetManager.getInstance(context) ?: return
            val ids = manager.getAppWidgetIds(ComponentName(context, NowPlayingWidget::class.java))
            if (ids.isEmpty()) {
                shown = null
                shownIds = ids
                cover = null
                coverUri = null
                return
            }
            val state = Playback.widgetState()
            if (!force && state == shown && ids.contentEquals(shownIds)) return
            shown = state
            shownIds = ids
            // Only an artwork that is shown is loaded and kept (#458).
            val artwork = state.artwork.takeIf { state.known }
            if (artwork != coverUri) {
                cover = null
                coverUri = artwork
                artwork?.let { loadCover(context, it) }
            }
            try {
                manager.updateAppWidget(ids, views(context, state))
            } catch (e: RuntimeException) {
                Log.w(TAG, "widget not updated: ${e.javaClass.simpleName}")
            }
        }

        private fun views(context: Context, state: WidgetState): RemoteViews {
            val views = RemoteViews(context.packageName, R.layout.widget_now_playing)
            val open = PendingIntent.getActivity(
                context,
                0,
                Intent(context, NowPlayingActivity::class.java),
                PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT,
            )
            views.setOnClickPendingIntent(R.id.widget_root, open)
            val known = state.known
            views.setTextViewText(
                R.id.widget_title,
                if (known) state.title else context.getString(R.string.widget_idle_title),
            )
            views.setTextViewText(
                R.id.widget_artist,
                if (known) state.artist.orEmpty() else context.getString(R.string.widget_idle_hint),
            )
            val bitmap = cover
            if (known && bitmap != null) {
                views.setImageViewBitmap(R.id.widget_cover, bitmap)
            } else {
                views.setImageViewResource(R.id.widget_cover, context.applicationInfo.icon)
            }
            views.setImageViewResource(
                R.id.widget_toggle,
                if (state.playing) R.drawable.widget_pause else R.drawable.widget_play,
            )
            views.setContentDescription(
                R.id.widget_toggle,
                context.getString(if (state.playing) R.string.widget_pause else R.string.widget_play),
            )
            // Without a known title, only Play remains: it opens the app.
            val skip = if (known) View.VISIBLE else View.GONE
            views.setViewVisibility(R.id.widget_previous, skip)
            views.setViewVisibility(R.id.widget_next, skip)
            views.setOnClickPendingIntent(R.id.widget_toggle, if (known) action(context, ACTION_TOGGLE) else open)
            views.setOnClickPendingIntent(R.id.widget_previous, action(context, ACTION_PREVIOUS))
            views.setOnClickPendingIntent(R.id.widget_next, action(context, ACTION_NEXT))
            return views
        }

        private fun action(context: Context, name: String): PendingIntent = PendingIntent.getBroadcast(
            context,
            0,
            Intent(context, WidgetActionReceiver::class.java).setAction(name),
            PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT,
        )

        /**
         * Artwork through the session's image loader (the notification's, which keeps the
         * last image: no second download), in memory only. That loader keeps a failure like an
         * image, until another artwork comes (Media3's `CacheBitmapLoader`, which the session
         * puts around any loader it is given): the next tries go around it (#461).
         */
        @OptIn(UnstableApi::class)
        private fun loadCover(context: Context, uri: Uri) {
            val loader = PlaybackService.current?.bitmapLoader?.takeIf { uri != failedUri }
                ?: DataSourceBitmapLoader.Builder(context).build()
            val future = try {
                loader.loadBitmap(uri)
            } catch (e: RuntimeException) {
                return coverFailed(uri)
            }
            future.addListener({
                val bitmap = try {
                    future.get()
                } catch (e: Exception) {
                    return@addListener coverFailed(uri)
                }
                // Not on the main thread (#276): the artwork is the 640 px cover of the
                // notification. Nor on "the loader's": with an image it already has, the listener
                // runs at once on the calling thread, this one (#537).
                val small = scaled(bitmap)
                Playback.onMain {
                    if (uri != coverUri) return@onMain
                    cover = small
                    refresh(context, force = true)
                }
            }, scaler)
        }

        /** Not loaded (offline...): the next redraw tries again (#458), nothing is drawn now. */
        private fun coverFailed(uri: Uri) {
            Playback.onMain {
                failedUri = uri
                if (uri == coverUri) coverUri = null
            }
        }

        /** An image that is too heavy would make the launcher refuse the update. */
        private fun scaled(bitmap: Bitmap): Bitmap {
            val side = maxOf(bitmap.width, bitmap.height)
            if (side <= COVER_PX) return bitmap
            val ratio = COVER_PX.toFloat() / side
            return Bitmap.createScaledBitmap(
                bitmap,
                (bitmap.width * ratio).toInt().coerceAtLeast(1),
                (bitmap.height * ratio).toInt().coerceAtLeast(1),
                true,
            )
        }
    }
}

/**
 * Widget buttons (gitea#329). Not exported: only the app's broadcasts reach it. Process
 * restarted by the tap (session not plugged in), or service stopped: nothing to command, the
 * widget goes back to "tap to open".
 */
class WidgetActionReceiver : BroadcastReceiver() {
    override fun onReceive(context: Context, intent: Intent) {
        val action = intent.action ?: return
        val app = context.applicationContext
        Playback.onMain {
            val state = Playback.widgetState()
            if (!state.live) return@onMain NowPlayingWidget.refresh(app, force = true)
            when (action) {
                NowPlayingWidget.ACTION_TOGGLE -> Playback.command(if (state.playing) "pause" else "play")
                NowPlayingWidget.ACTION_NEXT -> Playback.command("next")
                NowPlayingWidget.ACTION_PREVIOUS -> Playback.command("previous")
            }
        }
    }
}
