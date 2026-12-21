package dev.seaglass.mobile

import android.app.Activity
import android.content.Intent
import android.os.Bundle

/**
 * Drive mode (gitea#193): target of the `seaglass://drive` link and of the app shortcut (long
 * press on the icon), which Samsung's Modes and Routines can open when the car stereo
 * connects. No UI, like `NowPlayingActivity`: the request goes to Rust (held by `Playback`
 * if the app was not running), the app comes back to the foreground, then the activity
 * closes.
 */
class DriveActivity : Activity() {
    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        // Only the link and the shortcut it is the target of (#278).
        val data = intent?.takeIf { it.action == Intent.ACTION_VIEW }?.data
        if (data?.scheme == "seaglass" && data.host == "drive") {
            Playback.onMain { LaunchRequests.openDrive() }
            packageManager.getLaunchIntentForPackage(packageName)?.let(::startActivity)
        }
        finish()
    }
}
