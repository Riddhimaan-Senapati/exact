package exact.android

import android.content.Context
import android.security.keystore.KeyGenParameterSpec
import android.security.keystore.KeyProperties
import java.io.File
import java.security.KeyStore
import javax.crypto.Cipher
import javax.crypto.KeyGenerator
import javax.crypto.SecretKey
import javax.crypto.spec.GCMParameterSpec

internal object KeptSecretsNative {
    @JvmStatic external fun install(directory: String, cipher: KeptSecretsCipher)
}

/**
 * Keeps the app's `exact:secrets` in `noBackupFilesDir`, which neither backup nor device transfer
 * copies, sealed with a key that never leaves this device's Keystore.
 */
internal fun installKeptSecrets(context: Context) {
    val directory = File(context.noBackupFilesDir, "exact.secrets")
    KeptSecretsNative.install(directory.absolutePath, KeptSecretsCipher())
}

/** Seals each value with AES-GCM under the app's Keystore key, bound to its name. */
internal class KeptSecretsCipher {
    private val key: SecretKey by lazy(::keystoreKey)

    /** Seals [data] as [name], or opens it; null when the Keystore refuses or the tag fails. */
    fun seal(seal: Boolean, name: String, data: ByteArray): ByteArray? = try {
        if (seal) sealed(name, data) else opened(name, data)
    } catch (_: Exception) {
        null
    }

    private fun sealed(name: String, data: ByteArray): ByteArray {
        val cipher = Cipher.getInstance(TRANSFORMATION)
        cipher.init(Cipher.ENCRYPT_MODE, key)
        cipher.updateAAD(name.toByteArray())
        val iv = cipher.iv
        check(iv.size == IV_BYTES)
        return iv + cipher.doFinal(data)
    }

    private fun opened(name: String, sealed: ByteArray): ByteArray? {
        if (sealed.size < IV_BYTES + TAG_BITS / 8) return null
        val cipher = Cipher.getInstance(TRANSFORMATION)
        cipher.init(Cipher.DECRYPT_MODE, key, GCMParameterSpec(TAG_BITS, sealed, 0, IV_BYTES))
        cipher.updateAAD(name.toByteArray())
        return cipher.doFinal(sealed, IV_BYTES, sealed.size - IV_BYTES)
    }

    private companion object {
        const val ALIAS = "exact.secrets"
        const val TRANSFORMATION = "AES/GCM/NoPadding"
        const val IV_BYTES = 12
        const val TAG_BITS = 128

        @Synchronized
        fun keystoreKey(): SecretKey {
            val store = KeyStore.getInstance("AndroidKeyStore").apply { load(null) }
            (store.getKey(ALIAS, null) as? SecretKey)?.let { return it }
            val spec = KeyGenParameterSpec.Builder(
                ALIAS,
                KeyProperties.PURPOSE_ENCRYPT or KeyProperties.PURPOSE_DECRYPT,
            )
                .setBlockModes(KeyProperties.BLOCK_MODE_GCM)
                .setEncryptionPaddings(KeyProperties.ENCRYPTION_PADDING_NONE)
                .setKeySize(256)
                .build()
            return KeyGenerator.getInstance(KeyProperties.KEY_ALGORITHM_AES, "AndroidKeyStore")
                .apply { init(spec) }
                .generateKey()
        }
    }
}
