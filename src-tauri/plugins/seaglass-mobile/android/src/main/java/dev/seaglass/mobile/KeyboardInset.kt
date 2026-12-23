package dev.seaglass.mobile

import android.view.View
import android.view.ViewTreeObserver
import android.webkit.WebView
import androidx.core.view.ViewCompat
import androidx.core.view.WindowInsetsCompat

/**
 * Keyboard height for the UI (gitea#251). The app is edge to edge (`enableEdgeToEdge`, enforced
 * since Android 15): the keyboard covers the WebView without resizing it, and the page only
 * sees it in `visualViewport`, and not in every version (unchanged at first, shrunk in WebView
 * 159, #334). So we set the keyboard height, in CSS pixels, in the `--keyboard-inset` variable
 * of `<html>` (0 when it is closed), and pass it to `window.__seaglassKeyboard`
 * (`src/app/typing.svelte.ts`), as a script cannot follow a variable (#325).
 *
 * Purely additive listening: `OnGlobalLayoutListener` rereads the window insets on every
 * layout pass (opening the keyboard triggers one) without replacing the insets listener
 * of the WebView or of its parent. A pass can land on a value of the keyboard's animation,
 * so each change is read again once the animation is over (#275).
 *
 * Called by `MainActivity.onWebViewCreate` for every WebView: the one rebuilt after a swipe
 * from recents included (#268, #275).
 */
object KeyboardInset {
    /** Longer than the keyboard's show / hide animation (~250 ms on the S21). */
    private const val SETTLE_MS = 400L

    fun watch(webView: WebView) {
        var last = -1
        lateinit var settle: Runnable

        fun read(again: Boolean) {
            val insets = ViewCompat.getRootWindowInsets(webView) ?: return
            val px = insets.getInsets(WindowInsetsCompat.Type.ime()).bottom
            val css = Math.round(px / webView.resources.displayMetrics.density)
            // Schedule the settle pass even when the first layout read matches `last`: on
            // Android 11+, focus can trigger a layout pass before `ime().bottom` moves (#275).
            if (again) {
                webView.removeCallbacks(settle)
                webView.postDelayed(settle, SETTLE_MS)
            }
            if (css == last) return
            last = css
            webView.evaluateJavascript(
                "document.documentElement.style.setProperty('--keyboard-inset','${css}px');" +
                    "window.__seaglassKeyboard?.($css)",
                null,
            )
        }
        settle = Runnable { read(again = false) }
        val listener = ViewTreeObserver.OnGlobalLayoutListener { read(again = true) }
        webView.viewTreeObserver.addOnGlobalLayoutListener(listener)
        webView.addOnAttachStateChangeListener(object : View.OnAttachStateChangeListener {
            override fun onViewAttachedToWindow(v: View) {}

            override fun onViewDetachedFromWindow(v: View) {
                v.viewTreeObserver.removeOnGlobalLayoutListener(listener)
                v.removeCallbacks(settle)
                v.removeOnAttachStateChangeListener(this)
            }
        })
    }
}
