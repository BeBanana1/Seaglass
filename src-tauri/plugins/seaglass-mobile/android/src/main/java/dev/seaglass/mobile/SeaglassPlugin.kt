package dev.seaglass.mobile

import android.app.Activity
import android.app.Dialog
import android.graphics.Bitmap
import android.net.Uri
import android.view.ViewGroup
import android.view.WindowManager
import android.webkit.CookieManager
import android.webkit.WebResourceRequest
import android.webkit.WebSettings
import android.webkit.WebStorage
import android.webkit.WebView
import android.webkit.WebViewClient
import androidx.activity.ComponentActivity
import androidx.appcompat.app.AppCompatActivity
import androidx.media3.common.MediaMetadata
import app.tauri.annotation.Command
import app.tauri.annotation.InvokeArg
import app.tauri.annotation.TauriPlugin
import app.tauri.plugin.Channel
import app.tauri.plugin.Invoke
import app.tauri.plugin.JSObject
import app.tauri.plugin.Plugin
import app.tauri.plugin.PluginManager

@InvokeArg
class LoginArgs {
    lateinit var url: String
    lateinit var redirectPrefix: String
}

@InvokeArg
class ChannelArgs {
    lateinit var channel: Channel
}

@InvokeArg
class EngineStartArgs {
    lateinit var channel: Channel
    var exclusive: Boolean = false
}

/** An operation of `engine::Op` (fields depend on `op`), read by `Bridge`. */
class EngineArgs {
    lateinit var op: String
    var url: String? = null
    var start: Double? = null
    var gain: Double? = null
    var paused: Boolean? = null
    var position: Double? = null
    var on: Boolean? = null
    var level: Int? = null
    var muted: Boolean? = null
    /** Equalizer (gitea#467) with `play`, `currentGain` and `previewGain`; `null` = disabled. */
    internal var eq: EqSpec? = null
    /** Correlates `started` back to the `play` operation (#269). */
    var playId: Long? = null
    /** With `preload`: title, artist, album and artwork of the next track (#451). */
    internal var media: MediaMetadata = MediaMetadata.EMPTY
}

@InvokeArg
class ScreenArgs {
    var on: Boolean = false
}

@InvokeArg
class InstallArgs {
    lateinit var path: String
    lateinit var channel: Channel
}

/**
 * Commands that need the activity, or that only run at launch (event channels). The ones
 * that the player, the media session and the secrets send along the way go through
 * `Bridge` (gitea#169): the app may then have been swiped away from recents.
 *
 * Tauri keeps this instance for the whole process, built with the first activity, and only
 * hands it the first WebView (#268): after a swipe from recents and a reopen, that activity is
 * destroyed. Commands therefore take the live one from `PluginManager` (`live()`), and the
 * keyboard watch is attached by `MainActivity.onWebViewCreate`, which runs for every WebView.
 */
@TauriPlugin
class SeaglassPlugin(private val first: Activity) : Plugin(first) {
    /** The activity on screen, or `null` between a destroyed activity and the next one. */
    private fun live(): Activity? =
        (PluginManager.activity ?: first).takeIf { !it.isFinishing && !it.isDestroyed }

    /** Sign-in in progress: its activity and how to end it (#268). */
    private var login: Pair<Activity, () -> Unit>? = null

    /** The activity is going away: what is bound to it ends now, and its command answers. */
    override fun onDestroy(activity: AppCompatActivity) {
        login?.takeIf { it.first === activity }?.second?.invoke()
        QrScanner.abandon(activity)
        LocalNetwork.abandon(activity)
    }

    override fun onResume(activity: AppCompatActivity) {
        ApkInstaller.showWaiting(activity)
    }

    /** Installs the update APK already verified by Rust (`apk_update.rs`). If Android's
     *  verification refuses it (#367), `{reason}` is sent on `args.channel`, possibly after the
     *  command has answered. */
    @Command
    fun installApk(invoke: Invoke) {
        val args = invoke.parseArgs(InstallArgs::class.java)
        val activity = live() ?: return invoke.reject(NO_ACTIVITY)
        Playback.onMain {
            if (activity.isFinishing || activity.isDestroyed) {
                invoke.reject(NO_ACTIVITY)
                return@onMain
            }
            ApkInstaller.install(
                activity,
                args.path,
                onRefused = { reason -> args.channel.send(JSObject().apply { put("reason", reason) }) },
            ) { error ->
                if (error == null) invoke.resolve() else invoke.reject(error)
            }
        }
    }

    /** Scans a QR code (#115, #178): `{text}`, or `{}` if the user backed out.
     *  When Play services downloads the scanner module first, progress updates
     *  (`{downloading, percent?}`) are sent on `args.channel`. */
    @Command
    fun scanQr(invoke: Invoke) {
        val args = invoke.parseArgs(ChannelArgs::class.java)
        val activity = live() ?: return invoke.reject(NO_ACTIVITY)
        activity.runOnUiThread {
            // Destroyed meanwhile (#351): nothing would end the scan, and no other could start.
            if (activity.isFinishing || activity.isDestroyed) {
                invoke.reject(NO_ACTIVITY)
                return@runOnUiThread
            }
            QrScanner.scan(
                activity,
                onProgress = { downloading, percent ->
                    val o = JSObject()
                    o.put("downloading", downloading)
                    if (percent != null) o.put("percent", percent)
                    args.channel.send(o)
                },
            ) { text, error ->
                if (error != null) {
                    invoke.reject(error)
                } else {
                    val result = JSObject()
                    if (text != null) result.put("text", text)
                    invoke.resolve(result)
                }
            }
        }
    }

    /** Cancels an in-flight scanner module download before the camera opens (#178). */
    @Command
    fun cancelQrScan(invoke: Invoke) {
        QrScanner.cancelPendingInstall()
        invoke.resolve()
    }

    /** Drive mode (gitea#193): the screen stays on while it is open. */
    @Command
    fun keepScreenOn(invoke: Invoke) {
        val args = invoke.parseArgs(ScreenArgs::class.java)
        val activity = live() ?: return invoke.reject(NO_ACTIVITY)
        activity.runOnUiThread {
            // Destroyed meanwhile (#458): its window is no longer the one on screen.
            if (activity.isFinishing || activity.isDestroyed) {
                invoke.reject(NO_ACTIVITY)
                return@runOnUiThread
            }
            val flag = WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON
            if (args.on) activity.window.addFlags(flag) else activity.window.clearFlags(flag)
            invoke.resolve()
        }
    }

    /** Notifications for new releases turned on (gitea#435): Android 13+ permission. */
    @Command
    fun requestNotifications(invoke: Invoke) {
        val activity = live() ?: return invoke.reject(NO_ACTIVITY)
        activity.runOnUiThread {
            if (activity.isFinishing || activity.isDestroyed) {
                invoke.reject(NO_ACTIVITY)
                return@runOnUiThread
            }
            ReleaseNotifications.requestPermission(activity)
            invoke.resolve()
        }
    }

    /** The user links or uses the computer (#385): Android 17's local network permission, asked
     *  for if it is missing. `{granted}`. */
    @Command
    fun requestLocalNetwork(invoke: Invoke) {
        val activity = live() as? ComponentActivity ?: return invoke.reject(NO_ACTIVITY)
        activity.runOnUiThread {
            // Destroyed meanwhile: no prompt would ever answer.
            if (activity.isFinishing || activity.isDestroyed) {
                invoke.reject(NO_ACTIVITY)
                return@runOnUiThread
            }
            LocalNetwork.request(activity) { granted ->
                invoke.resolve(JSObject().apply { put("granted", granted) })
            }
        }
    }

    /** Creates the player (once per process) and sends its events back on `channel`. */
    @Command
    fun engineStart(invoke: Invoke) {
        val args = invoke.parseArgs(EngineStartArgs::class.java)
        val context = first.applicationContext
        Playback.onMain {
            Playback.start(context, args.channel, args.exclusive)
            invoke.resolve()
        }
    }

    /** Media session actions (notification, headphones), sent back on `channel`. */
    @Command
    fun sessionStart(invoke: Invoke) {
        val args = invoke.parseArgs(ChannelArgs::class.java)
        Playback.onMain {
            Playback.attachSession(args.channel)
            invoke.resolve()
        }
    }

    /**
     * TIDAL sign-in (gitea#24): Android has only one WebView for the app, so the sign-in page
     * opens in a separate WebView, without Tauri IPC. The first navigation to the redirect
     * is blocked and its URL handed back to Rust, which extracts the PKCE code from it.
     */
    @Command
    fun login(invoke: Invoke) {
        val args = invoke.parseArgs(LoginArgs::class.java)
        val redirectPrefix = Uri.parse(args.redirectPrefix)
        val activity = live() ?: return invoke.reject("login unavailable")
        activity.runOnUiThread {
            if (login != null || activity.isFinishing || activity.isDestroyed) {
                invoke.reject("login unavailable")
                return@runOnUiThread
            }
            val webView = WebView(activity)
            val dialog = Dialog(activity, android.R.style.Theme_DeviceDefault_NoActionBar)
            var done = false

            fun finish(url: String?) {
                if (done) return
                done = true
                login = null
                webView.stopLoading()
                // Before `destroy()` (#278): a destroyed WebView ignores these calls.
                clearPage(webView)
                if (dialog.isShowing) {
                    runCatching { dialog.dismiss() }
                }
                // Not now (#537): `finish` may run inside one of this WebView's own callbacks, and
                // Chromium still uses it when they return. Detached first, whatever became of the
                // dialog: an attached WebView must not be destroyed.
                (webView.parent as? ViewGroup)?.removeView(webView)
                Playback.onMain { webView.destroy() }
                clearLoginData()
                val result = JSObject()
                if (url != null) result.put("url", url)
                invoke.resolve(result)
            }
            login = activity to { finish(null) }

            webView.settings.javaScriptEnabled = true
            webView.settings.domStorageEnabled = true
            // Web pages only (gitea#145): no device files (true by default before Android 11)
            // and no content providers.
            webView.settings.allowFileAccess = false
            webView.settings.allowContentAccess = false
            webView.settings.mixedContentMode = WebSettings.MIXED_CONTENT_NEVER_ALLOW
            // Ignored since Android 8, where nothing is saved anyway (#278).
            @Suppress("DEPRECATION")
            webView.settings.saveFormData = false
            webView.webViewClient = object : WebViewClient() {
                override fun shouldOverrideUrlLoading(view: WebView, request: WebResourceRequest): Boolean {
                    if (request.isForMainFrame && matchesRedirect(request.url, redirectPrefix)) {
                        finish(request.url.toString())
                        return true
                    }
                    // Any other scheme (`intent:`, `file:`, `javascript:`…) is blocked.
                    return request.url.scheme?.equals("https", ignoreCase = true) != true
                }

                // Safety net: a redirect that does not go through shouldOverrideUrlLoading.
                override fun onPageStarted(view: WebView, url: String, favicon: Bitmap?) {
                    val parsed = runCatching { Uri.parse(url) }.getOrNull() ?: return
                    if (matchesRedirect(parsed, redirectPrefix)) finish(url)
                }
            }
            dialog.setContentView(webView)
            // No screenshot, screen recording or recents thumbnail of the sign-in page (#278).
            dialog.window?.addFlags(WindowManager.LayoutParams.FLAG_SECURE)
            dialog.setOnCancelListener { finish(null) }
            dialog.setOnDismissListener { finish(null) }
            if (activity.isFinishing || activity.isDestroyed) {
                finish(null)
                return@runOnUiThread
            }
            try {
                dialog.show()
            } catch (_: RuntimeException) {
                finish(null)
                return@runOnUiThread
            }
            clearPage(webView)
            clearLoginData {
                if (!done) webView.loadUrl(args.url)
            }
        }
    }

    private fun matchesRedirect(url: Uri, prefix: Uri): Boolean {
        val schemeOk = url.scheme?.equals(prefix.scheme, ignoreCase = true) == true
        val hostOk = url.host?.equals(prefix.host, ignoreCase = true) == true
        val portOk = url.port == prefix.port
        val expectedPath = prefix.path ?: return false
        val actualPath = url.path ?: return false
        val pathOk = actualPath == expectedPath || actualPath.startsWith("$expectedPath/")
        return schemeOk && hostOk && portOk && pathOk
    }

    /** What the sign-in WebView itself keeps: HTTP cache (shared on disk), forms, history. */
    private fun clearPage(webView: WebView) {
        webView.clearCache(true)
        webView.clearFormData()
        webView.clearHistory()
    }

    /**
     * Sign-in page data (gitea#258), before and after use: TIDAL's web session must not survive,
     * and a new sign-in may pick another account. `WebStorage` and `CookieManager` are shared by
     * the whole process, but the app's interface keeps nothing in either: its state is in Rust.
     */
    private fun clearLoginData(afterCookies: (() -> Unit)? = null) {
        WebStorage.getInstance().deleteAllData()
        val cookies = CookieManager.getInstance()
        cookies.removeAllCookies {
            cookies.flush()
            afterCookies?.invoke()
        }
    }

    private companion object {
        /** Between a destroyed activity and the next one (swipe from recents, #268). */
        const val NO_ACTIVITY = "no activity"
    }
}
