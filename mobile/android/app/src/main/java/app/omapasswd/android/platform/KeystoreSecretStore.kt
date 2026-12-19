package app.omapasswd.android.platform

import android.security.keystore.KeyGenParameterSpec
import android.security.keystore.KeyProperties
import app.omapasswd.ffi.FfiException
import app.omapasswd.ffi.SecretStore
import java.security.KeyStore
import javax.crypto.Cipher
import javax.crypto.KeyGenerator
import javax.crypto.SecretKey
import javax.crypto.spec.GCMParameterSpec

/**
 * Sela o `device.json` com uma chave AES-256-GCM do Android Keystore (D3).
 * A chave não pede autenticação, mas só funciona com o aparelho
 * desbloqueado (`setUnlockedDeviceRequired`), e por isso exige bloqueio de
 * tela. Se ela sumir ou ficar inválida, [open] falha e o FFI trata o
 * `device.json` como ilegível.
 *
 * Formato: versão (1 byte) + IV (12 bytes) + texto cifrado com a tag.
 */
class KeystoreSecretStore(private val alias: String = DEFAULT_ALIAS) : SecretStore {
    private val keyStore: KeyStore by lazy { KeyStore.getInstance(PROVIDER).apply { load(null) } }

    override fun seal(plain: ByteArray): ByteArray = guard {
        val cipher = Cipher.getInstance(TRANSFORMATION)
        cipher.init(Cipher.ENCRYPT_MODE, key() ?: createKey())
        val iv = cipher.iv
        check(iv.size == IV_BYTES) { "IV de ${iv.size} bytes" }
        byteArrayOf(VERSION) + iv + cipher.doFinal(plain)
    }

    override fun open(sealed: ByteArray): ByteArray = guard {
        require(sealed.size > 1 + IV_BYTES && sealed[0] == VERSION) { "selagem em formato desconhecido" }
        val key = key() ?: throw FfiException.Store("a chave do Keystore não existe mais")
        val cipher = Cipher.getInstance(TRANSFORMATION)
        cipher.init(Cipher.DECRYPT_MODE, key, GCMParameterSpec(TAG_BITS, sealed, 1, IV_BYTES))
        cipher.doFinal(sealed, 1 + IV_BYTES, sealed.size - 1 - IV_BYTES)
    }

    /** Apaga a chave (ao sair da conta). */
    fun deleteKey() {
        if (keyStore.containsAlias(alias)) keyStore.deleteEntry(alias)
    }

    private fun key(): SecretKey? = (keyStore.getEntry(alias, null) as? KeyStore.SecretKeyEntry)?.secretKey

    private fun createKey(): SecretKey {
        val spec = KeyGenParameterSpec.Builder(alias, KeyProperties.PURPOSE_ENCRYPT or KeyProperties.PURPOSE_DECRYPT)
            .setBlockModes(KeyProperties.BLOCK_MODE_GCM)
            .setEncryptionPaddings(KeyProperties.ENCRYPTION_PADDING_NONE)
            .setKeySize(256)
            .setUnlockedDeviceRequired(true)
            .build()
        return KeyGenerator.getInstance(KeyProperties.KEY_ALGORITHM_AES, PROVIDER).run {
            init(spec)
            generateKey()
        }
    }

    /**
     * Qualquer falha do Keystore (chave invalidada pela remoção do bloqueio
     * de tela, aparelho travado, dados corrompidos) vira um erro do FFI.
     */
    private inline fun <T> guard(block: () -> T): T = try {
        block()
    } catch (e: FfiException) {
        throw e
    } catch (e: Exception) {
        throw FfiException.Store("${e.javaClass.simpleName}: ${e.message}")
    }

    companion object {
        const val DEFAULT_ALIAS = "omapasswd-device"
        private const val PROVIDER = "AndroidKeyStore"
        private const val TRANSFORMATION = "AES/GCM/NoPadding"
        private const val IV_BYTES = 12
        private const val TAG_BITS = 128
        private const val VERSION: Byte = 1
    }
}
