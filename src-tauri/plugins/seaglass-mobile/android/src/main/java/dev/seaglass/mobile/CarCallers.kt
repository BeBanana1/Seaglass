package dev.seaglass.mobile

import android.content.Context
import android.content.pm.PackageManager
import android.os.Build
import android.os.Process
import android.util.Log
import androidx.annotation.OptIn
import androidx.media3.common.util.UnstableApi
import androidx.media3.session.MediaSession
import java.security.MessageDigest

/**
 * Who may browse the car library and start a pin from it (GitHub #245). `PlaybackService` is
 * exported for Android Auto, so any installed app can bind it: without this check, it could
 * list the pins (liked tracks, listening history) and make the app call TIDAL with the user's
 * session, as often as it likes.
 *
 * Allowed:
 * - the app itself;
 * - the system: its uid, an app signed with the platform key, or a controller Media3 trusts
 *   (`MEDIA_CONTENT_CONTROL`, such as SystemUI and Bluetooth, or an app given Notification
 *   access, which can already control every media session);
 * - Android Auto, recognized by its package **and** one of its production signing keys.
 *   `MediaSession.isAutoCompanionController` only compares the package name, which another app
 *   can take where Android Auto is not installed.
 *
 * Everyone else keeps the playback commands (earbuds, lock screen, notification, Gitea #145),
 * but not the library.
 */
@OptIn(UnstableApi::class)
internal object CarCallers {
    private const val TAG = "SeaglassPlayback"

    private const val ANDROID_AUTO = "com.google.android.projection.gearhead"

    /**
     * SHA-256 of Android Auto's production signing certificates, the original one and the
     * rotated one, as UAMP's `allowed_media_browser_callers.xml` lists them.
     */
    private val ANDROID_AUTO_KEYS = listOf(
        "fd:b0:0c:43:db:de:8b:51:cb:31:2a:a8:1d:3b:5f:a1:77:13:ad:b9:4b:28:f5:98:d7:7f:8e:b8:9d:ac:ee:df",
        "1c:a8:dc:c0:be:d3:cb:d8:72:d2:cb:79:12:00:c0:29:2c:a9:97:57:68:a8:2d:67:6b:8b:42:4f:b6:5b:52:95",
    ).map(::fingerprint)

    /** Uids already logged, so that `logcat` says once per process who connects and why. */
    private val logged = HashSet<Int>()

    /** Whether `controller` may use the library (browse, `onSetMediaItems`). */
    fun allowed(context: Context, controller: MediaSession.ControllerInfo): Boolean {
        val uid = controller.uid
        val reason = when {
            uid == Process.myUid() -> "self"
            uid == Process.SYSTEM_UID -> "system"
            controller.isTrusted -> "trusted"
            platformSigned(context, uid) -> "platform"
            androidAuto(context, uid) -> "android-auto"
            else -> null
        }
        if (uid != Process.myUid() && synchronized(logged) { logged.add(uid) }) {
            val who = "${controller.packageName} (uid $uid)"
            if (reason != null) Log.i(TAG, "car library open to $who: $reason")
            else Log.i(TAG, "car library refused to $who")
        }
        return reason != null
    }

    private fun platformSigned(context: Context, uid: Int): Boolean = try {
        context.packageManager.checkSignatures(Process.SYSTEM_UID, uid) == PackageManager.SIGNATURE_MATCH
    } catch (e: RuntimeException) {
        false
    }

    /** A uid that holds Android Auto's package, signed with one of its production keys. */
    private fun androidAuto(context: Context, uid: Int): Boolean = try {
        val pm = context.packageManager
        if (pm.getPackagesForUid(uid)?.contains(ANDROID_AUTO) != true) {
            false
        } else if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.P) {
            // By uid, and through the key's rotation history.
            ANDROID_AUTO_KEYS.any { pm.hasSigningCertificate(uid, it, PackageManager.CERT_INPUT_SHA256) }
        } else {
            @Suppress("DEPRECATION")
            val signatures = pm.getPackageInfo(ANDROID_AUTO, PackageManager.GET_SIGNATURES).signatures
            // A single signer, as UAMP's `PackageValidator` requires: Android Auto has one, and
            // a package signed by several is not taken for it on one match.
            val only = signatures?.singleOrNull()
            if (only == null) {
                false
            } else {
                val hash = MessageDigest.getInstance("SHA-256").digest(only.toByteArray())
                ANDROID_AUTO_KEYS.any { it.contentEquals(hash) }
            }
        }
    } catch (e: PackageManager.NameNotFoundException) {
        false
    } catch (e: RuntimeException) {
        false
    }

    private fun fingerprint(hex: String): ByteArray =
        hex.split(':').map { it.toInt(16).toByte() }.toByteArray()
}
