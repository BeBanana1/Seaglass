package dev.seaglass.mobile

import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent

/**
 * Receives `PackageInstaller` status broadcasts via an explicit manifest receiver
 * (required when committing with `FLAG_MUTABLE` on Android 14+).
 */
class InstallStatusReceiver : BroadcastReceiver() {
    override fun onReceive(context: Context, intent: Intent) {
        ApkInstaller.onStatus(context.applicationContext, intent)
    }
}
