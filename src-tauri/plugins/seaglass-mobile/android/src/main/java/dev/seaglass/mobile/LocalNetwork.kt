package dev.seaglass.mobile

import android.app.Activity
import android.content.Context
import android.content.pm.PackageManager
import android.os.Build
import android.util.Log
import androidx.activity.ComponentActivity
import androidx.activity.result.ActivityResultLauncher
import androidx.activity.result.contract.ActivityResultContracts

/**
 * Access to the local network (#385), where the linked computer is. Android 17 blocks it for an
 * app with `targetSdk` 37 until the user grants a permission: without it, a connection to a local
 * address, native sockets included, only ends in a timeout. Before Android 17, nothing to ask.
 *
 * Main thread only, except [granted].
 */
object LocalNetwork {
    private const val TAG = "SeaglassLocalNetwork"

    /** `Manifest.permission.ACCESS_LOCAL_NETWORK`, which `compileSdk` 36 does not have. */
    private const val PERMISSION = "android.permission.ACCESS_LOCAL_NETWORK"
    private const val FIRST_SDK = 37
    private const val KEY = "seaglass-local-network"

    /** The prompt on screen: its activity, and what waits for its answer. */
    private class Asking(val activity: Activity) {
        val waiting = mutableListOf<(Boolean) -> Unit>()
        var launcher: ActivityResultLauncher<String>? = null
        var launched = false
    }

    private var asking: Asking? = null

    fun granted(context: Context): Boolean =
        Build.VERSION.SDK_INT < FIRST_SDK ||
            context.checkSelfPermission(PERMISSION) == PackageManager.PERMISSION_GRANTED

    /**
     * `done(granted)`, after Android's prompt if the permission is missing. Refused twice, Android
     * no longer shows it and answers "refused" at once.
     */
    fun request(activity: ComponentActivity, done: (Boolean) -> Unit) {
        if (granted(activity)) return done(true)
        asking?.let { current ->
            if (current.activity === activity) {
                // A second request would cancel the prompt on screen.
                current.waiting.add(done)
                return
            }
            finish(current, false)
        }
        val current = Asking(activity)
        current.waiting.add(done)
        asking = current
        try {
            // Registered at the time of asking, without a lifecycle owner, which would have to be
            // before the activity starts: `finish` unregisters it.
            val launcher = activity.activityResultRegistry.register(
                KEY,
                ActivityResultContracts.RequestPermission(),
            ) { granted ->
                // Before `register` returns, this is the answer to a prompt from before Android
                // rebuilt the activity: its request is gone, and it says nothing of this one.
                if (current.launched) finish(current, granted)
            }
            current.launcher = launcher
            current.launched = true
            launcher.launch(PERMISSION)
        } catch (e: RuntimeException) {
            Log.w(TAG, "cannot ask for the local network permission", e)
            finish(current, false)
        }
    }

    /** The activity is going away with the prompt: what waits for it goes on. */
    fun abandon(activity: Activity) {
        asking?.takeIf { it.activity === activity }?.let { finish(it, granted(activity)) }
    }

    private fun finish(current: Asking, granted: Boolean) {
        if (asking !== current) return
        asking = null
        current.launcher?.unregister()
        current.waiting.forEach { it(granted) }
    }
}
