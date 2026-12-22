package dev.seaglass.app

import android.content.res.Configuration
import android.os.Bundle
import android.view.KeyEvent
import android.webkit.WebView
import androidx.activity.OnBackPressedCallback
import androidx.activity.enableEdgeToEdge
import dev.seaglass.mobile.KeyboardInset
import dev.seaglass.mobile.RemoteVolumeKeys
import kotlin.math.roundToInt

class MainActivity : TauriActivity() {
  // Back is asked of the UI (`src/lib/backButton.ts`): `window.__seaglassBack()` closes what
  // is open and returns true, otherwise Android receives Back and sends the app to the
  // background. Not through the WebView history (Wry's `handleBackNavigation`): it ignores
  // entries pushed without a user gesture, such as those of a view opened by a link (gitea#193).
  override val handleBackNavigation: Boolean = false

  private var page: WebView? = null

  override fun onCreate(savedInstanceState: Bundle?) {
    enableEdgeToEdge()
    super.onCreate(savedInstanceState)
  }

  override fun dispatchKeyEvent(event: KeyEvent): Boolean {
    if (RemoteVolumeKeys.handle(event)) return true
    return super.dispatchKeyEvent(event)
  }

  // The page stays when the system's font or display size changes (`configChanges`, #315). It
  // follows the display size by itself, but the WebView only reads the font size when created.
  override fun onConfigurationChanged(newConfig: Configuration) {
    super.onConfigurationChanged(newConfig)
    page?.settings?.textZoom = (newConfig.fontScale * 100).roundToInt()
  }

  override fun onWebViewCreate(webView: WebView) {
    page = webView
    // Here rather than in the plugin's `load`, which Tauri calls for the first WebView only:
    // the one rebuilt after a swipe from recents needs it too (#268, #275).
    KeyboardInset.watch(webView)
    val callback = object : OnBackPressedCallback(true) {
      override fun handleOnBackPressed() {
        webView.evaluateJavascript("window.__seaglassBack ? window.__seaglassBack() : false") { result ->
          // The answer comes back later: the activity may be gone by then (#268).
          if (isFinishing || isDestroyed) return@evaluateJavascript
          if (result != "true") {
            isEnabled = false
            onBackPressedDispatcher.onBackPressed()
            isEnabled = true
          }
        }
      }
    }
    onBackPressedDispatcher.addCallback(this, callback)
  }
}
