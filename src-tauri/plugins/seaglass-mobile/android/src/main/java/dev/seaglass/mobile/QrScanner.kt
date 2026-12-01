package dev.seaglass.mobile

import android.app.Activity
import android.util.Log
import com.google.mlkit.common.MlKitException
import com.google.mlkit.vision.barcode.common.Barcode
import com.google.mlkit.vision.codescanner.GmsBarcodeScannerOptions
import com.google.mlkit.vision.codescanner.GmsBarcodeScanning

/**
 * QR code scan (#115) through Google's code scanner: Play services shows its own camera
 * screen and only hands back the text, so the app needs no camera permission. Used to read
 * the PC remote's `url#code` when linking a computer.
 */
object QrScanner {
    private const val TAG = "SeaglassScan"

    /** Error prefix recognized by Rust: no scanner (Play services missing or too old). */
    const val UNAVAILABLE = "scanner-unavailable"

    /**
     * `done(text, null)` with the read text, `done(null, null)` if the user backed out,
     * `done(null, error)` otherwise. Called on the main thread.
     */
    fun scan(activity: Activity, done: (String?, String?) -> Unit) {
        var answered = false
        fun answer(text: String?, error: String?) {
            if (answered) return
            answered = true
            done(text, error)
        }
        val options = GmsBarcodeScannerOptions.Builder()
            .setBarcodeFormats(Barcode.FORMAT_QR_CODE)
            .build()
        try {
            GmsBarcodeScanning.getClient(activity, options)
                .startScan()
                .addOnSuccessListener { barcode -> answer(barcode.rawValue, null) }
                .addOnCanceledListener { answer(null, null) }
                .addOnFailureListener { e ->
                    if ((e as? MlKitException)?.errorCode == MlKitException.CODE_SCANNER_CANCELLED) {
                        answer(null, null)
                    } else {
                        Log.w(TAG, "QR scan failed", e)
                        answer(null, "$UNAVAILABLE: ${e.message}")
                    }
                }
        } catch (e: Exception) {
            // No Play services at all: the client cannot even be created.
            Log.w(TAG, "QR scanner unavailable", e)
            answer(null, "$UNAVAILABLE: ${e.message}")
        }
    }
}
