package dev.seaglass.mobile

import android.app.Activity
import android.app.Dialog
import android.graphics.Bitmap
import android.net.Uri
import android.view.WindowManager
import android.webkit.CookieManager
import android.webkit.WebResourceRequest
import android.webkit.WebSettings
import android.webkit.WebStorage
import android.webkit.WebView
import android.webkit.WebViewClient
import app.tauri.annotation.Command
import app.tauri.annotation.InvokeArg
import app.tauri.annotation.TauriPlugin
import app.tauri.plugin.Channel
import app.tauri.plugin.Invoke
import app.tauri.plugin.JSObject
import app.tauri.plugin.Plugin

@InvokeArg
class LoginArgs {
    lateinit var url: String
    lateinit var redirectPrefix: String
}

@InvokeArg
class ChannelArgs {
    lateinit var channel: Channel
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
    /** Equalizer (gitea#467) with `play` and `currentGain`; `null` = disabled. */
    internal var eq: EqSpec? = null
    /** Correlates `started` back to the `play` operation (#269). */
    var playId: Long? = null
}

@InvokeArg
class ScreenArgs {
    var on: Boolean = false
}

@InvokeArg
class InstallArgs {
    lateinit var path: String
}

/**
 * Commands that need the activity, or that only run at launch (event channels). The ones
 * that the player, the media session and the secrets send along the way go through
 * `Bridge` (gitea#169): the app may then have been swiped away from recents.
 */
@TauriPlugin
class SeaglassPlugin(private val activity: Activity) : Plugin(activity) {
    /** The app's WebView: the keyboard height is passed to it (gitea#251). */
    override fun load(webView: WebView) {
        KeyboardInset.watch(webView)
    }

    /** Installs the update APK already verified by Rust (`apk_update.rs`). */
    @Command
    fun installApk(invoke: Invoke) {
        val args = invoke.parseArgs(InstallArgs::class.java)
        Playback.onMain {
            ApkInstaller.install(activity, args.path) { error ->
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
        activity.runOnUiThread {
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
        activity.runOnUiThread {
            val flag = WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON
            if (args.on) activity.window.addFlags(flag) else activity.window.clearFlags(flag)
            invoke.resolve()
        }
    }

    /** Notifications for new releases turned on (gitea#435): Android 13+ permission. */
    @Command
    fun requestNotifications(invoke: Invoke) {
        activity.runOnUiThread {
            ReleaseNotifications.requestPermission(activity)
            invoke.resolve()
        }
    }

    /** Creates the player (once per process) and sends its events back on `channel`. */
    @Command
    fun engineStart(invoke: Invoke) {
        val args = invoke.parseArgs(ChannelArgs::class.java)
        val context = activity.applicationContext
        Playback.onMain {
            Playback.start(context, args.channel)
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

    private var loginInProgress = false

    /**
     * TIDAL sign-in (gitea#24): Android has only one WebView for the app, so the sign-in page
     * opens in a separate WebView, without Tauri IPC. The first navigation to the redirect
     * is blocked and its URL handed back to Rust, which extracts the PKCE code from it.
     */
    @Command
    fun login(invoke: Invoke) {
        val args = invoke.parseArgs(LoginArgs::class.java)
        val redirectPrefix = Uri.parse(args.redirectPrefix)
        activity.runOnUiThread {
            if (loginInProgress || activity.isFinishing || activity.isDestroyed) {
                invoke.reject("login unavailable")
                return@runOnUiThread
            }
            loginInProgress = true
            val webView = WebView(activity)
            val dialog = Dialog(activity, android.R.style.Theme_DeviceDefault_NoActionBar)
            var done = false

            fun finish(url: String?) {
                if (done) return
                done = true
                loginInProgress = false
                webView.stopLoading()
                if (dialog.isShowing) {
                    runCatching { dialog.dismiss() }
                }
                webView.destroy()
                clearLoginData(null)
                val result = JSObject()
                if (url != null) result.put("url", url)
                invoke.resolve(result)
            }

            webView.settings.javaScriptEnabled = true
            webView.settings.domStorageEnabled = true
            // Web pages only (gitea#145): no device files (true by default before Android 11)
            // and no content providers.
            webView.settings.allowFileAccess = false
            webView.settings.allowContentAccess = false
            webView.settings.mixedContentMode = WebSettings.MIXED_CONTENT_NEVER_ALLOW
            webView.webViewClient = object : WebViewClient() {
                override fun shouldOverrideUrlLoading(view: WebView, request: WebResourceRequest): Boolean {
                    if (request.isForMainFrame && matchesRedirect(request.url, redirectPrefix)) {
                        finish(request.url.toString())
                        return true
                    }
                    // Any other scheme (`intent:`, `file:`, `javascript:`…) is blocked.
                    return request.url.scheme != "https"
                }

                // Safety net: a redirect that does not go through shouldOverrideUrlLoading.
                override fun onPageStarted(view: WebView, url: String, favicon: Bitmap?) {
                    val parsed = runCatching { Uri.parse(url) }.getOrNull() ?: return
                    if (matchesRedirect(parsed, redirectPrefix)) finish(url)
                }
            }
            dialog.setContentView(webView)
            dialog.setOnCancelListener { finish(null) }
            dialog.setOnDismissListener { finish(null) }
            if (activity.isFinishing || activity.isDestroyed) {
                finish(null)
                return@runOnUiThread
            }
            dialog.show()
            clearLoginData(webView) {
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

    /**
     * Sign-in page data (gitea#258), before and after use: TIDAL's web session must not survive,
     * and a new sign-in may pick another account. `CookieManager` is shared by the whole
     * process, but the app's interface has no cookies.
     */
    private fun clearLoginData(webView: WebView?, afterCookies: (() -> Unit)? = null) {
        WebStorage.getInstance().deleteAllData()
        webView?.clearCache(true)
        webView?.clearFormData()
        val cookies = CookieManager.getInstance()
        cookies.removeAllCookies {
            cookies.flush()
            afterCookies?.invoke()
        }
    }
}
