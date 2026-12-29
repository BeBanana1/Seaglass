package dev.seaglass.mobile

import android.content.Context
import android.security.keystore.KeyGenParameterSpec
import android.security.keystore.KeyPermanentlyInvalidatedException
import android.security.keystore.KeyProperties
import android.util.Base64
import android.util.Log
import java.security.InvalidAlgorithmParameterException
import java.security.KeyStore
import javax.crypto.BadPaddingException
import javax.crypto.Cipher
import javax.crypto.KeyGenerator
import javax.crypto.SecretKey
import javax.crypto.spec.GCMParameterSpec

/**
 * The app's secrets (gitea#24, TIDAL refresh token): encrypted with AES-256 GCM by a key
 * generated in the Android Keystore, which never leaves it. Only the IV and the ciphertext
 * are stored in the app's private preferences. No value is logged.
 */
internal class SecretStore(context: Context) {
    private val prefs = context.getSharedPreferences(PREFS, Context.MODE_PRIVATE)

    /**
     * The Keystore key, looked up once (#276): each lookup loads the Keystore over Binder.
     * Dropped when it turns out to be invalid, so that the next call looks it up again.
     */
    @Volatile
    private var cached: SecretKey? = null

    /**
     * `null` if there is no secret, or if it can never be read again (then erased). Any
     * other failure, a Keystore that is not ready yet for one (#268), is thrown: the secret
     * stays, and the next attempt may read it.
     */
    fun get(name: String): String? {
        val stored = prefs.getString(name, null) ?: return null
        return try {
            val parts = stored.split(':', limit = 2)
            require(parts.size == 2)
            val iv = Base64.decode(parts[0], Base64.NO_WRAP)
            val data = Base64.decode(parts[1], Base64.NO_WRAP)
            require(iv.size == IV_BYTES)
            val cipher = Cipher.getInstance(TRANSFORMATION)
            cipher.init(Cipher.DECRYPT_MODE, key(), GCMParameterSpec(TAG_BITS, iv))
            String(cipher.doFinal(data), Charsets.UTF_8)
        } catch (e: BadPaddingException) {
            // Failed tag (`AEADBadTagException`): another key encrypted it (backup restored on
            // another device...). Unreadable forever: forgotten, the user signs in again.
            forget(name, e)
        } catch (e: KeyPermanentlyInvalidatedException) {
            dropKey()
            forget(name, e)
        } catch (e: InvalidAlgorithmParameterException) {
            forget(name, e)
        } catch (e: IllegalArgumentException) {
            forget(name, e)
        }
    }

    fun set(name: String, value: String) {
        val cipher = Cipher.getInstance(TRANSFORMATION)
        try {
            cipher.init(Cipher.ENCRYPT_MODE, key())
        } catch (_: KeyPermanentlyInvalidatedException) {
            // The invalidated key is gone from the store; generate a fresh one and retry once.
            dropKey()
            cipher.init(Cipher.ENCRYPT_MODE, key())
        }
        val data = cipher.doFinal(value.toByteArray(Charsets.UTF_8))
        val stored = Base64.encodeToString(cipher.iv, Base64.NO_WRAP) + ":" +
            Base64.encodeToString(data, Base64.NO_WRAP)
        if (!prefs.edit().putString(name, stored).commit()) {
            throw IllegalStateException("cannot write the secret")
        }
    }

    /**
     * `false` if the secret did not exist. Throws if it is still on disk (#458): it comes back in
     * memory too, for the app goes on with it (a sign-out that failed) until the next attempt.
     */
    fun delete(name: String): Boolean {
        val stored = prefs.getString(name, null) ?: return false
        if (!prefs.edit().remove(name).commit()) {
            prefs.edit().putString(name, stored).apply()
            throw IllegalStateException("cannot erase the secret")
        }
        return true
    }

    private fun forget(name: String, e: Exception): String? {
        Log.w(TAG, "secret \"$name\" unreadable, erased (${e.javaClass.simpleName})")
        // Unreadable anyway: left on disk, it is erased by the next read.
        runCatching { delete(name) }
        return null
    }

    private fun dropKey() {
        cached = null
        runCatching {
            KeyStore.getInstance(KEYSTORE).apply { load(null) }.deleteEntry(KEY_ALIAS)
        }
    }

    private fun key(): SecretKey {
        cached?.let { return it }
        val store = KeyStore.getInstance(KEYSTORE).apply { load(null) }
        val key = (store.getKey(KEY_ALIAS, null) as? SecretKey) ?: generate()
        cached = key
        return key
    }

    private fun generate(): SecretKey {
        val generator = KeyGenerator.getInstance(KeyProperties.KEY_ALGORITHM_AES, KEYSTORE)
        generator.init(
            KeyGenParameterSpec.Builder(
                KEY_ALIAS,
                KeyProperties.PURPOSE_ENCRYPT or KeyProperties.PURPOSE_DECRYPT,
            )
                .setBlockModes(KeyProperties.BLOCK_MODE_GCM)
                .setEncryptionPaddings(KeyProperties.ENCRYPTION_PADDING_NONE)
                .setKeySize(256)
                .build(),
        )
        return generator.generateKey()
    }

    private companion object {
        const val TAG = "SeaglassSecrets"
        const val PREFS = "seaglass-secrets"
        const val KEYSTORE = "AndroidKeyStore"
        const val KEY_ALIAS = "seaglass-secrets"
        const val TRANSFORMATION = "AES/GCM/NoPadding"
        const val TAG_BITS = 128
        /** The Keystore's GCM IV, 96 bits. */
        const val IV_BYTES = 12
    }
}
