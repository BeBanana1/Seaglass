package dev.seaglass.mobile

import android.view.View
import android.view.ViewTreeObserver
import android.webkit.WebView
import androidx.core.view.ViewCompat
import androidx.core.view.WindowInsetsCompat

/**
 * Keyboard height for the UI (gitea#251). The app is edge to edge (`enableEdgeToEdge`, enforced
 * since Android 15): the keyboard covers the WebView without resizing it, and the page
 * does not see it (`visualViewport` unchanged). So we set the keyboard height, in CSS
 * pixels, in the `--keyboard-inset` variable of `<html>` (0 when it is closed).
 *
 * Purely additive listening: `OnGlobalLayoutListener` rereads the window insets on every
 * layout pass (opening the keyboard triggers one) without replacing the insets listener
 * of the WebView or of its parent.
 */
object KeyboardInset {
    fun watch(webView: WebView) {
        var last = -1
        val listener = ViewTreeObserver.OnGlobalLayoutListener {
            val insets = ViewCompat.getRootWindowInsets(webView) ?: return@OnGlobalLayoutListener
            val px = insets.getInsets(WindowInsetsCompat.Type.ime()).bottom
            val css = Math.round(px / webView.resources.displayMetrics.density)
            if (css == last) return@OnGlobalLayoutListener
            last = css
            webView.evaluateJavascript(
                "document.documentElement.style.setProperty('--keyboard-inset','${css}px')",
                null,
            )
        }
        webView.viewTreeObserver.addOnGlobalLayoutListener(listener)
        webView.addOnAttachStateChangeListener(object : View.OnAttachStateChangeListener {
            override fun onViewAttachedToWindow(v: View) {}

            override fun onViewDetachedFromWindow(v: View) {
                v.viewTreeObserver.removeOnGlobalLayoutListener(listener)
                v.removeOnAttachStateChangeListener(this)
            }
        })
    }
}
