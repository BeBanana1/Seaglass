package dev.seaglass.mobile

import android.app.Activity
import android.app.Dialog
import android.os.Handler
import android.os.Looper
import android.util.Log
import com.google.android.gms.common.ConnectionResult
import com.google.android.gms.common.GoogleApiAvailability
import com.google.android.gms.common.api.ApiException
import com.google.android.gms.common.moduleinstall.InstallStatusListener
import com.google.android.gms.common.moduleinstall.ModuleInstall
import com.google.android.gms.common.moduleinstall.ModuleInstallClient
import com.google.android.gms.common.moduleinstall.ModuleInstallRequest
import com.google.android.gms.common.moduleinstall.ModuleInstallStatusUpdate
import com.google.android.gms.common.moduleinstall.ModuleInstallStatusUpdate.InstallState
import com.google.mlkit.common.MlKitException
import com.google.mlkit.vision.barcode.common.Barcode
import com.google.mlkit.vision.codescanner.GmsBarcodeScannerOptions
import com.google.mlkit.vision.codescanner.GmsBarcodeScanning
import java.util.concurrent.Executor

/**
 * QR code scan (#115, #178) through Google's code scanner: Play services shows its own
 * camera screen and only hands back the text, so the app needs no camera permission. Used
 * to read the PC remote's `url#code` when linking a computer.
 *
 * Sideloaded APKs do not trigger the manifest's install-time module fetch, so availability
 * is checked and requested on demand through [ModuleInstall] before `startScan()`.
 */
object QrScanner {
    private const val TAG = "SeaglassScan"
    // `play-services-code-scanner:16.1.0`'s `startScan()` enforces `221500000` internally.
    private const val MIN_GMS_VERSION = 221500000
    private const val INSTALL_TIMEOUT_MS = 60_000L
    private const val GMS_RESOLUTION_REQUEST = 9102

    /** Play services missing, disabled, invalid, or too old. */
    const val UNAVAILABLE = "scanner-unavailable"

    /** Module download still in progress or timed out before completing. */
    const val DOWNLOADING = "scanner-downloading"

    /** Module download or availability check failed. */
    const val DOWNLOAD_FAILED = "scanner-download-failed"

    /** Other scan error (suffixed with the error code when available). */
    const val FAILED = "scanner-failed"

    private val mainHandler = Handler(Looper.getMainLooper())
    private val mainExecutor = Executor { mainHandler.post(it) }
    private var active = false
    private var cancelPending: (() -> Unit)? = null

    /** The scan's activity and how to end it: that activity may be destroyed mid-scan (#268). */
    private var session: Pair<Activity, () -> Unit>? = null
    private var errorDialog: Dialog? = null

    /** `activity` is being destroyed: a scan bound to it answers "backed out" and frees `active`. */
    fun abandon(activity: Activity) {
        session?.takeIf { it.first === activity }?.second?.invoke()
    }

    /** Cancels an in-flight module download before the camera opens (#178). */
    fun cancelPendingInstall() {
        mainHandler.post { cancelPending?.invoke() }
    }

    /**
     * `onProgress(downloading, percent)` is invoked on the main thread when the scanner module
     * download starts/progresses (`downloading = true`, `percent = null` if bytes are not known
     * yet) and with `(false, null)` right before the camera opens.
     * `done(text, null)` with the read text, `done(null, null)` if the user backed out,
     * `done(null, error)` otherwise. Called on the main thread.
     */
    fun scan(
        activity: Activity,
        onProgress: (Boolean, Int?) -> Unit,
        done: (String?, String?) -> Unit,
    ) {
        if (active) {
            done(null, "$FAILED: ${MlKitException.CODE_SCANNER_TASK_IN_PROGRESS}")
            return
        }
        active = true

        var answered = false
        var launched = false
        var installListener: InstallStatusListener? = null
        var timeoutRunnable: Runnable? = null
        var moduleInstallClient: ModuleInstallClient? = null

        fun clearInstallWatch() {
            timeoutRunnable?.let { mainHandler.removeCallbacks(it) }
            timeoutRunnable = null
            val listener = installListener ?: return
            installListener = null
            runCatching { moduleInstallClient?.unregisterListener(listener) }
        }

        fun finish(text: String?, error: String?) {
            if (answered) return
            answered = true
            active = false
            session = null
            cancelPending = null
            clearInstallWatch()
            errorDialog?.let { dialog ->
                errorDialog = null
                if (dialog.isShowing) runCatching { dialog.dismiss() }
            }
            done(text, error)
        }
        session = activity to { finish(null, null) }

        val availability = GoogleApiAvailability.getInstance()
        val gms = availability.isGooglePlayServicesAvailable(activity, MIN_GMS_VERSION)
        if (gms == ConnectionResult.SERVICE_UPDATING) {
            Log.w(TAG, "Google Play services updating: code=$gms")
            finish(null, "$DOWNLOADING: gms=$gms")
            return
        }
        if (gms != ConnectionResult.SUCCESS) {
            val apkVersion = runCatching { availability.getApkVersion(activity) }.getOrDefault(-1)
            Log.w(TAG, "Google Play services unavailable: code=$gms apkVersion=$apkVersion")
            if (tryResolveGms(activity, gms, ::finish)) return
            finish(null, "$UNAVAILABLE: gms=$gms")
            return
        }

        val options = GmsBarcodeScannerOptions.Builder()
            .setBarcodeFormats(Barcode.FORMAT_QR_CODE)
            .build()
        val scanner = try {
            GmsBarcodeScanning.getClient(activity, options)
        } catch (e: Exception) {
            Log.w(TAG, "QR scanner client unavailable", e)
            finish(null, "$UNAVAILABLE: ${e.message}")
            return
        }
        val moduleInstall = try {
            ModuleInstall.getClient(activity)
        } catch (e: Exception) {
            Log.w(TAG, "ModuleInstall client unavailable", e)
            finish(null, "$UNAVAILABLE: ${e.message}")
            return
        }
        moduleInstallClient = moduleInstall

        fun resetTimeout() {
            timeoutRunnable?.let { mainHandler.removeCallbacks(it) }
            val r = Runnable {
                Log.w(TAG, "QR scanner module install timed out")
                finish(null, "$DOWNLOADING: timeout")
            }
            timeoutRunnable = r
            mainHandler.postDelayed(r, INSTALL_TIMEOUT_MS)
        }

        fun launchScan() {
            if (answered || launched) return
            launched = true
            cancelPending = null
            if (activity.isFinishing || activity.isDestroyed || !activity.hasWindowFocus()) {
                finish(null, null)
                return
            }
            try {
                scanner.startScan()
                    .addOnSuccessListener { barcode -> finish(barcode.rawValue, null) }
                    .addOnCanceledListener { finish(null, null) }
                    .addOnFailureListener { e ->
                        val code = (e as? MlKitException)?.errorCode
                        when (code) {
                            MlKitException.CODE_SCANNER_CANCELLED -> finish(null, null)
                            MlKitException.CODE_SCANNER_GOOGLE_PLAY_SERVICES_VERSION_TOO_OLD -> {
                                Log.w(TAG, "Play services too old for QR scanner (code=$code)", e)
                                if (tryResolveGms(
                                        activity,
                                        ConnectionResult.SERVICE_VERSION_UPDATE_REQUIRED,
                                        ::finish,
                                    )
                                ) {
                                    return@addOnFailureListener
                                }
                                finish(null, "$UNAVAILABLE: code=$code")
                            }
                            MlKitException.CODE_SCANNER_UNAVAILABLE,
                            MlKitException.UNAVAILABLE -> {
                                Log.w(TAG, "QR scanner module not ready (code=$code)", e)
                                finish(null, "$DOWNLOADING: code=$code")
                            }
                            null -> {
                                Log.w(TAG, "QR scan failed", e)
                                finish(null, "$FAILED: ${e.javaClass.simpleName}")
                            }
                            else -> {
                                Log.w(TAG, "QR scan failed (code=$code)", e)
                                finish(null, "$FAILED: $code")
                            }
                        }
                    }
            } catch (e: Exception) {
                Log.w(TAG, "QR scan failed to start", e)
                finish(null, "$FAILED: ${e.javaClass.simpleName}")
            }
        }

        moduleInstall.areModulesAvailable(scanner)
            .addOnSuccessListener { availability ->
                if (answered) return@addOnSuccessListener
                if (availability.areModulesAvailable()) {
                    launchScan()
                    return@addOnSuccessListener
                }

                Log.i(TAG, "QR scanner module missing; requesting download via ModuleInstall")
                cancelPending = { finish(null, null) }
                onProgress(true, null)
                resetTimeout()

                val listener = object : InstallStatusListener {
                    private var lastBytes = -1L

                    override fun onInstallStatusUpdated(update: ModuleInstallStatusUpdate) {
                        if (answered) return
                        val info = update.progressInfo
                        val percent = if (info != null && info.totalBytesToDownload > 0L) {
                            if (info.bytesDownloaded > lastBytes) {
                                lastBytes = info.bytesDownloaded
                                resetTimeout()
                            }
                            ((info.bytesDownloaded * 100L) / info.totalBytesToDownload)
                                .toInt()
                                .coerceIn(0, 100)
                        } else {
                            null
                        }
                        when (update.installState) {
                            InstallState.STATE_PENDING,
                            InstallState.STATE_DOWNLOADING,
                            InstallState.STATE_INSTALLING -> onProgress(true, percent)
                            InstallState.STATE_DOWNLOAD_PAUSED -> {
                                Log.w(TAG, "QR scanner module install paused")
                                finish(null, "$DOWNLOADING: paused")
                            }
                            InstallState.STATE_COMPLETED -> {
                                clearInstallWatch()
                                onProgress(false, null)
                                launchScan()
                            }
                            InstallState.STATE_FAILED,
                            InstallState.STATE_CANCELED -> {
                                Log.w(
                                    TAG,
                                    "QR scanner module install ended: state=${update.installState} err=${update.errorCode}",
                                )
                                finish(
                                    null,
                                    "$DOWNLOAD_FAILED: state=${update.installState} err=${update.errorCode}",
                                )
                            }
                        }
                    }
                }
                installListener = listener

                val request = ModuleInstallRequest.newBuilder()
                    .addApi(scanner)
                    .setListener(listener, mainExecutor)
                    .build()

                moduleInstall.installModules(request)
                    .addOnSuccessListener { installResp ->
                        if (answered) return@addOnSuccessListener
                        if (installResp.areModulesAlreadyInstalled()) {
                            clearInstallWatch()
                            onProgress(false, null)
                            launchScan()
                        }
                    }
                    .addOnCanceledListener { finish(null, null) }
                    .addOnFailureListener { e ->
                        Log.w(TAG, "QR scanner module install request failed", e)
                        val gmsCode = gmsErrorFrom(e)
                        if (gmsCode != null) {
                            if (tryResolveGms(activity, gmsCode, ::finish)) return@addOnFailureListener
                            finish(null, "$UNAVAILABLE: status=$gmsCode")
                        } else {
                            finish(null, "$DOWNLOAD_FAILED: ${errorDetail(e)}")
                        }
                    }
            }
            .addOnCanceledListener { finish(null, null) }
            .addOnFailureListener { e ->
                Log.w(TAG, "QR scanner module availability check failed", e)
                val gmsCode = gmsErrorFrom(e)
                if (gmsCode != null) {
                    if (tryResolveGms(activity, gmsCode, ::finish)) return@addOnFailureListener
                    finish(null, "$UNAVAILABLE: status=$gmsCode")
                } else {
                    finish(null, "$DOWNLOAD_FAILED: ${errorDetail(e)}")
                }
            }
    }

    private fun tryResolveGms(
        activity: Activity,
        gmsCode: Int,
        finish: (String?, String?) -> Unit,
    ): Boolean {
        val availability = GoogleApiAvailability.getInstance()
        if (!availability.isUserResolvableError(gmsCode) ||
            activity.isFinishing ||
            activity.isDestroyed
        ) {
            return false
        }
        val dialog = availability.getErrorDialog(activity, gmsCode, GMS_RESOLUTION_REQUEST) {
            finish(null, null)
        } ?: return false
        // Clicking the positive action launches Play Store / Settings and dismisses the
        // dialog without firing OnCancelListener; clear `active` cleanly on dismiss too.
        dialog.setOnDismissListener { finish(null, null) }
        val shown = runCatching { dialog.show() }
            .onFailure { Log.w(TAG, "Could not show Play services resolution dialog", it) }
            .isSuccess
        if (shown) {
            errorDialog = dialog
            val apkVersion = runCatching { availability.getApkVersion(activity) }.getOrDefault(-1)
            Log.i(TAG, "Showing Play services resolution dialog: code=$gmsCode apkVersion=$apkVersion")
        }
        return shown
    }

    private fun gmsErrorFrom(e: Exception): Int? {
        val status = (e as? ApiException)?.statusCode ?: return null
        return when (status) {
            ConnectionResult.SERVICE_MISSING,
            ConnectionResult.SERVICE_VERSION_UPDATE_REQUIRED,
            ConnectionResult.SERVICE_DISABLED,
            ConnectionResult.SERVICE_INVALID -> status
            else -> null
        }
    }

    private fun errorDetail(e: Exception): String =
        (e as? ApiException)?.let { "status=${it.statusCode}" }
            ?: e.message
            ?: e.javaClass.simpleName
}
