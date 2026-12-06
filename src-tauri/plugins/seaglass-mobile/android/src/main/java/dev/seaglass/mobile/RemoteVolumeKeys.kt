package dev.seaglass.mobile

import android.view.KeyEvent

/**
 * Intercepts hardware volume keys while the app is in the foreground and actively controlling a
 * linked computer (#192).
 *
 * When inactive (background, lock screen, phone playback, or setting disabled), [handle] returns
 * `false` immediately so Android handles the system volume stream as usual.
 */
object RemoteVolumeKeys {
    private const val STEP = 5

    @Volatile
    var active: Boolean = false

    fun handle(event: KeyEvent): Boolean {
        if (!active) return false
        val delta = when (event.keyCode) {
            KeyEvent.KEYCODE_VOLUME_UP -> STEP
            KeyEvent.KEYCODE_VOLUME_DOWN -> -STEP
            else -> return false
        }
        return when (event.action) {
            KeyEvent.ACTION_DOWN -> {
                if (!event.isCanceled) {
                    Playback.remoteVolumeStep(delta)
                }
                true
            }
            // Swallow the matching release too so Android does not adjust phone volume on key up.
            KeyEvent.ACTION_UP -> true
            else -> false
        }
    }
}
