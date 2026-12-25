package dev.seaglass.mobile

import android.app.Activity
import android.content.Intent
import android.os.Bundle

/**
 * Computer link from the PC's web remote (#202): target of
 * `seaglass://link?host=…&code=…`. No UI, like `PinActivity`: the address and code go
 * to Rust (validated and held until the UI pre-fills Settings › Connections › Linked computer),
 * the app comes back to the foreground, then the activity closes. Never logs the code.
 */
class LinkActivity : Activity() {
    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        val uri = intent
            ?.takeIf { it.action == Intent.ACTION_VIEW }
            ?.data
            ?.takeIf { it.scheme == "seaglass" && it.host == "link" }
        val host = uri?.getQueryParameter("host")?.take(256)
        val code = uri?.getQueryParameter("code")?.take(64)
        // Nothing to link: the app is not brought forward (#278).
        if (!host.isNullOrBlank() && !code.isNullOrBlank()) {
            Playback.onMain { LaunchRequests.linkComputer(host, code) }
            packageManager.getLaunchIntentForPackage(packageName)?.let(::startActivity)
        }
        finish()
    }
}
