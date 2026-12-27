package dev.seaglass.mobile

import android.app.Activity
import android.content.Context
import android.content.pm.PackageManager
import android.os.Build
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
    /** `Manifest.permission.ACCESS_LOCAL_NETWORK`, which `compileSdk` 36 does not have. */
    private const val PERMISSION = "android.permission.ACCESS_LOCAL_NETWORK"
    private const val FIRST_SDK = 37
    private const val KEY = "seaglass-local-network"

    /** The prompt on screen: its activity and what waits for its answer. */
    private var asking: Pair<Activity, MutableList<(Boolean) -> Unit>>? = null

    fun granted(context: Context): Boolean =
        Build.VERSION.SDK_INT < FIRST_SDK ||
            context.checkSelfPermission(PERMISSION) == PackageManager.PERMISSION_GRANTED

    /**
     * `done(granted)`, after Android's prompt if the permission is missing. Refused twice, Android
     * no longer shows it and answers "refused" at once.
     */
    fun request(activity: ComponentActivity, done: (Boolean) -> Unit) {
        if (granted(activity)) return done(true)
        asking?.let { (_, waiting) ->
            // A second request would cancel the prompt on screen.
            waiting.add(done)
            return
        }
        asking = activity to mutableListOf(done)
        var launcher: ActivityResultLauncher<String>? = null
        // Registered at the time of asking, not with a lifecycle owner, which would have to be
        // before the activity starts.
        launcher = activity.activityResultRegistry.register(
            KEY,
            ActivityResultContracts.RequestPermission(),
        ) { granted ->
            launcher?.unregister()
            finish(granted)
        }
        launcher.launch(PERMISSION)
    }

    /** The activity is going away with the prompt: what waits for it goes on. */
    fun abandon(activity: Activity) {
        if (asking?.first === activity) finish(granted(activity))
    }

    private fun finish(granted: Boolean) {
        val waiting = asking?.second ?: return
        asking = null
        waiting.forEach { it(granted) }
    }
}
