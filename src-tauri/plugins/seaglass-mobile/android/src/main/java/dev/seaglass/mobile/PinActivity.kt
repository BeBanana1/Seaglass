package dev.seaglass.mobile

import android.app.Activity
import android.content.Intent
import android.os.Bundle

/**
 * Pin to play (gitea#335): target of the icon shortcuts (`PinShortcuts`) and of the
 * `seaglass://pin/<key>` link, which Samsung's Modes and Routines can open. No UI, like
 * `DriveActivity`: the key goes to Rust (held by `Playback` if the app was not running),
 * which validates it; the app comes back to the foreground, then the activity closes.
 */
class PinActivity : Activity() {
    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        // Pin keys are uuids, `album-<id>`, mix ids and a few names (`liked-tracks`, `later`):
        // anything else is not one, and does not bring the app forward either (#278).
        val key = intent?.takeIf { it.action == Intent.ACTION_VIEW }?.data
            ?.takeIf { it.scheme == "seaglass" && it.host == "pin" }
            ?.lastPathSegment
            ?.takeIf { KEY.matches(it) }
        if (key != null) {
            Playback.onMain { LaunchRequests.openPin(key) }
            packageManager.getLaunchIntentForPackage(packageName)?.let(::startActivity)
        }
        finish()
    }

    private companion object {
        val KEY = Regex("[A-Za-z0-9_.:-]{1,128}")
    }
}
