package dev.seaglass.mobile

import android.app.Activity
import android.app.PendingIntent
import android.content.Context
import android.content.Intent
import android.content.pm.PackageInstaller
import android.net.Uri
import android.os.Build
import android.os.Handler
import android.os.Looper
import android.provider.Settings
import android.util.Log
import android.widget.Toast
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.LifecycleOwner
import app.tauri.plugin.PluginManager
import java.io.File
import java.io.IOException
import java.lang.ref.WeakReference

/**
 * Installing an update (gitea#24): the APK, already downloaded and verified by Rust (SHA-256
 * from the manifest), goes through a `PackageInstaller` session. Android shows its
 * confirmation dialog and rejects an APK signed with a different key than the installed app.
 */
object ApkInstaller {
    private const val TAG = "SeaglassUpdate"
    private const val ACTION = "dev.seaglass.mobile.INSTALL_STATUS"

    /** Message recognized by Rust: Seaglass is not yet allowed to install apps. */
    const val NEEDS_PERMISSION = "install-permission"

    /**
     * Developer verification (#367): `PackageInstaller.EXTRA_DEVELOPER_VERIFICATION_FAILURE_REASON`
     * and two of its values, spelled out because they only exist since API 36.1 and this module
     * compiles against 36.
     */
    private const val VERIFICATION_REASON = "android.content.pm.extra.DEVELOPER_VERIFICATION_FAILURE_REASON"
    private const val REASON_NETWORK_UNAVAILABLE = 1
    private const val REASON_DEVELOPER_BLOCKED = 2

    /** How long Android may take to answer a session handed to it, its verification included. */
    private const val ANSWER_TIMEOUT_MS = 120_000L

    private val main = Handler(Looper.getMainLooper())

    /** `giveUp`, due until Android answers. */
    @Volatile
    private var timeout: Runnable? = null

    @Volatile
    private var activeSessionId: Int = PackageInstaller.SessionInfo.INVALID_ID

    /** Pending answer: called once, when the confirmation is shown or on failure. */
    private var pending: ((String?) -> Unit)? = null

    /** Told why Android's verification refused the APK, even after `pending` was called (#367). */
    private var refused: ((String) -> Unit)? = null

    /** Confirmation to show once the app is back on screen (`showWaiting`). */
    private var waiting: Intent? = null

    /** The activity that asked for the install, or the last one back on screen since. */
    private var latest = WeakReference<Activity>(null)

    /**
     * `done(null)` when the confirmation dialog is shown, `done(message)` otherwise.
     * `onRefused` gets a reason (`refusal`) if Android's verification refuses the APK, before or
     * after that dialog; `done(null)` is then called too if it was not yet.
     * Called on the main thread.
     */
    fun install(activity: Activity, path: String, onRefused: (String) -> Unit, done: (String?) -> Unit) {
        // One install at a time (#268): a second answer would replace the first one's.
        if (pending != null) {
            done("install in progress")
            return
        }
        latest = WeakReference(activity)
        val context = activity.applicationContext
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O &&
            !context.packageManager.canRequestPackageInstalls()
        ) {
            // Seaglass's "Install unknown apps" setting; the user retries.
            try {
                activity.startActivity(
                    Intent(Settings.ACTION_MANAGE_UNKNOWN_APP_SOURCES, Uri.parse("package:${context.packageName}")),
                )
                done(NEEDS_PERMISSION)
            } catch (e: Exception) {
                Log.w(TAG, "cannot open unknown-app-sources settings", e)
                done("install failed: ${e.javaClass.simpleName}")
            }
            return
        }
        val (cacheRoot, file) = try {
            context.cacheDir.canonicalFile to File(path).canonicalFile
        } catch (e: IOException) {
            done("invalid update path")
            return
        }
        if (!file.path.startsWith(cacheRoot.path + File.separator)) {
            done("invalid update path")
            return
        }
        pending = done
        refused = onRefused
        // Copying a few tens of MB: off the main thread.
        Thread {
            val installer = context.packageManager.packageInstaller
            // An earlier install the user never confirmed: its session is dropped (#268).
            val previous = activeSessionId
            if (previous != PackageInstaller.SessionInfo.INVALID_ID) {
                activeSessionId = PackageInstaller.SessionInfo.INVALID_ID
                runCatching { installer.abandonSession(previous) }
            }
            var sessionId = PackageInstaller.SessionInfo.INVALID_ID
            try {
                val params = PackageInstaller.SessionParams(PackageInstaller.SessionParams.MODE_FULL_INSTALL)
                params.setAppPackageName(context.packageName)
                sessionId = installer.createSession(params)
                activeSessionId = sessionId
                installer.openSession(sessionId).use { session ->
                    session.openWrite("seaglass.apk", 0, file.length()).use { out ->
                        file.inputStream().use { it.copyTo(out) }
                        session.fsync(out)
                    }
                    // Explicit receiver required when using FLAG_MUTABLE on Android 14+.
                    val intent = Intent(context, InstallStatusReceiver::class.java).setAction(ACTION)
                    val flags = PendingIntent.FLAG_UPDATE_CURRENT or
                        (if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) PendingIntent.FLAG_MUTABLE else 0)
                    // Before the commit: the answer, on another thread, cancels it.
                    val late = Runnable { giveUp(installer, sessionId) }
                    timeout = late
                    main.postDelayed(late, ANSWER_TIMEOUT_MS)
                    session.commit(PendingIntent.getBroadcast(context, sessionId, intent, flags).intentSender)
                }
            } catch (e: Exception) {
                Log.w(TAG, "cannot create the install session", e)
                if (sessionId != PackageInstaller.SessionInfo.INVALID_ID) {
                    activeSessionId = PackageInstaller.SessionInfo.INVALID_ID
                    runCatching { installer.abandonSession(sessionId) }
                }
                Playback.onMain {
                    refused = null
                    answer("install failed: ${e.javaClass.simpleName}")
                }
            } finally {
                file.delete()
            }
        }.start()
    }

    /**
     * Android never answered (#537): without this, the update would stay "installing" and every
     * other try be refused until the app restarts. A confirmation that waits for the app to come back
     * on screen is an answer.
     */
    private fun giveUp(installer: PackageInstaller, sessionId: Int) {
        if (activeSessionId != sessionId || pending == null || waiting != null) return
        Log.w(TAG, "no answer from the package installer")
        endSession()
        runCatching { installer.abandonSession(sessionId) }
        answer("install timed out")
    }

    private fun cancelTimeout() {
        timeout?.let(main::removeCallbacks)
        timeout = null
    }

    private fun answer(message: String?) {
        cancelTimeout()
        pending?.invoke(message)
        pending = null
    }

    /** The session is over: nothing more is expected from Android, nor told to Rust. */
    private fun endSession() {
        cancelTimeout()
        activeSessionId = PackageInstaller.SessionInfo.INVALID_ID
        refused = null
    }

    /**
     * The app is on screen again: the confirmation that came meanwhile, if any. Since Android 10,
     * the system silently drops an activity started from the background (#351).
     */
    fun showWaiting(activity: Activity) {
        latest = WeakReference(activity)
        val confirm = waiting ?: return
        waiting = null
        show(activity, confirm)
    }

    private fun show(context: Context, confirm: Intent) {
        try {
            context.startActivity(confirm)
            answer(null)
        } catch (e: Exception) {
            Log.w(TAG, "cannot start install confirmation", e)
            endSession()
            answer("install failed: ${e.javaClass.simpleName}")
        }
    }

    /**
     * `PluginManager` keeps the oldest activity alive, or none: the one on screen may be another. A
     * wrong "no" would leave the install waiting until the user leaves the app and comes back.
     */
    private fun onScreen(): Boolean =
        listOf(PluginManager.activity, latest.get()).any {
            (it as? LifecycleOwner)?.lifecycle?.currentState?.isAtLeast(Lifecycle.State.STARTED) == true
        }

    /**
     * Why Android's verification refused the APK (#367), as `apk_update::UpdateRefusal` reads
     * it, or `null` for anything else, a cancellation included: all are `STATUS_FAILURE_ABORTED`.
     */
    private fun refusal(intent: Intent, message: String?): String? =
        if (intent.hasExtra(VERIFICATION_REASON)) {
            when (intent.getIntExtra(VERIFICATION_REASON, 0)) {
                REASON_DEVELOPER_BLOCKED -> "unverified"
                REASON_NETWORK_UNAVAILABLE -> "offline"
                else -> "incomplete"
            }
        } else {
            // Before API 36.1, no reason: a package verifier (Play Protect…) said no, or nothing.
            when {
                message == null -> null
                message.startsWith("INSTALL_FAILED_VERIFICATION_FAILURE") -> "blocked"
                message.startsWith("INSTALL_FAILED_VERIFICATION_TIMEOUT") -> "incomplete"
                else -> null
            }
        }

    internal fun onStatus(ctx: Context, intent: Intent) {
        if (intent.action != ACTION) return
        val sessionId = intent.getIntExtra(
            PackageInstaller.EXTRA_SESSION_ID,
            PackageInstaller.SessionInfo.INVALID_ID,
        )
        val expected = activeSessionId
        if (expected == PackageInstaller.SessionInfo.INVALID_ID || sessionId != expected) {
            return
        }
        val status = intent.getIntExtra(PackageInstaller.EXTRA_STATUS, PackageInstaller.STATUS_FAILURE)
        when (status) {
            PackageInstaller.STATUS_PENDING_USER_ACTION -> {
                @Suppress("DEPRECATION")
                val confirm = intent.getParcelableExtra<Intent>(Intent.EXTRA_INTENT)
                if (confirm == null) {
                    endSession()
                    answer("install confirmation missing")
                    return
                }
                confirm.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
                if (onScreen()) show(ctx, confirm) else waiting = confirm
            }
            // On success, Android replaces the process: nothing to do.
            PackageInstaller.STATUS_SUCCESS -> {
                endSession()
                Log.i(TAG, "update installed")
            }
            else -> {
                val onRefused = refused
                endSession()
                waiting = null
                val message = intent.getStringExtra(PackageInstaller.EXTRA_STATUS_MESSAGE)
                Log.w(TAG, "install rejected ($status): $message")
                val reason = refusal(intent, message)
                if (reason != null) {
                    // Same status as a cancellation, but the user did not choose it: the UI explains.
                    onRefused?.invoke(reason)
                    answer(null)
                } else if (pending != null) {
                    answer("install rejected ($status)")
                } else if (status != PackageInstaller.STATUS_FAILURE_ABORTED) {
                    // After the confirmation: the UI already has its answer, so warn here.
                    Toast.makeText(ctx, ctx.getString(R.string.install_rejected, status), Toast.LENGTH_LONG).show()
                }
            }
        }
    }
}
