package app.omapasswd.android.platform

import android.app.Activity
import android.hardware.biometrics.BiometricManager
import android.hardware.biometrics.BiometricManager.Authenticators.BIOMETRIC_STRONG
import android.hardware.biometrics.BiometricPrompt
import android.os.Build
import android.os.CancellationSignal
import android.security.keystore.KeyGenParameterSpec
import android.security.keystore.KeyPermanentlyInvalidatedException
import android.security.keystore.KeyProperties
import android.util.Base64
import android.view.accessibility.AccessibilityManager
import java.security.KeyStore
import javax.crypto.Cipher
import javax.crypto.KeyGenerator
import javax.crypto.SecretKey
import javax.crypto.spec.GCMParameterSpec
import kotlin.coroutines.resume
import kotlin.coroutines.resumeWithException
import kotlinx.coroutines.suspendCancellableCoroutine

enum class BiometricAvailability {
    Available,

    /** Há sensor forte, mas nenhuma digital ou rosto cadastrado. */
    NoneEnrolled,

    /** Só biometria de classe fraca, ou nenhuma. */
    NoStrongBiometric,
}

/** A chave da biometria foi invalidada (biometria nova cadastrada no aparelho). */
class BiometricInvalidatedException : Exception("biometria invalidada")

/** O usuário cancelou ou escolheu a senha. */
class BiometricCancelledException : Exception("biometria cancelada")

/** Prompt e textos do diálogo do sistema. */
data class BiometricTexts(val title: String, val subtitle: String, val usePassword: String, val description: String? = null)

/**
 * Guarda a KEK da conta cifrada por uma chave do Keystore que só abre com
 * biometria forte (D4). A lógica de quando oferecer fica em [BiometricPolicy].
 */
interface BiometricGate {
    fun availability(): BiometricAvailability

    /** Há uma KEK guardada. */
    fun isEnrolled(): Boolean

    /** Cifra e guarda a KEK depois de uma autenticação biométrica. */
    suspend fun enroll(activity: Activity, texts: BiometricTexts, kek: ByteArray)

    /** Autentica e devolve a KEK. */
    suspend fun unlock(activity: Activity, texts: BiometricTexts): ByteArray

    /** Apaga a chave do Keystore e a KEK cifrada. */
    fun clear()
}

/** O painel do sistema tem um X para fechar: conferido no Android 17 (Galaxy S20 FE). */
val PROMPT_HAS_CLOSE = Build.VERSION.SDK_INT >= 37

class KeystoreBiometricGate(
    private val prefs: Prefs,
    private val manager: () -> BiometricManager?,
    private val alias: String = "omapasswd-biometric",
) : BiometricGate {
    private val keyStore by lazy { KeyStore.getInstance("AndroidKeyStore").apply { load(null) } }

    override fun availability(): BiometricAvailability = when (manager()?.canAuthenticate(BIOMETRIC_STRONG)) {
        BiometricManager.BIOMETRIC_SUCCESS -> BiometricAvailability.Available
        BiometricManager.BIOMETRIC_ERROR_NONE_ENROLLED -> BiometricAvailability.NoneEnrolled
        else -> BiometricAvailability.NoStrongBiometric
    }

    override fun isEnrolled() = prefs.getString(SEALED) != null && keyStore.containsAlias(alias)

    override suspend fun enroll(activity: Activity, texts: BiometricTexts, kek: ByteArray) {
        clear()
        val cipher = Cipher.getInstance(TRANSFORMATION).apply { init(Cipher.ENCRYPT_MODE, createKey()) }
        val ok = prompt(activity, texts, cipher)
        val sealed = cipher.iv + ok.doFinal(kek)
        prefs.putString(SEALED, Base64.encodeToString(sealed, Base64.NO_WRAP))
    }

    override suspend fun unlock(activity: Activity, texts: BiometricTexts): ByteArray {
        val sealed = prefs.getString(SEALED)?.let { Base64.decode(it, Base64.NO_WRAP) } ?: throw BiometricInvalidatedException()
        val key = keyStore.getKey(alias, null) as? SecretKey ?: throw BiometricInvalidatedException()
        val cipher = Cipher.getInstance(TRANSFORMATION)
        try {
            cipher.init(Cipher.DECRYPT_MODE, key, GCMParameterSpec(128, sealed, 0, IV))
        } catch (_: KeyPermanentlyInvalidatedException) {
            throw BiometricInvalidatedException()
        }
        val ok = prompt(activity, texts, cipher)
        return ok.doFinal(sealed, IV, sealed.size - IV)
    }

    override fun clear() {
        prefs.putString(SEALED, null)
        if (keyStore.containsAlias(alias)) keyStore.deleteEntry(alias)
    }

    private fun createKey(): SecretKey {
        val spec = KeyGenParameterSpec.Builder(alias, KeyProperties.PURPOSE_ENCRYPT or KeyProperties.PURPOSE_DECRYPT)
            .setBlockModes(KeyProperties.BLOCK_MODE_GCM)
            .setEncryptionPaddings(KeyProperties.ENCRYPTION_PADDING_NONE)
            .setKeySize(256)
            .setUserAuthenticationRequired(true)
            .setUserAuthenticationParameters(0, KeyProperties.AUTH_BIOMETRIC_STRONG)
            .setInvalidatedByBiometricEnrollment(true)
            .build()
        return KeyGenerator.getInstance(KeyProperties.KEY_ALGORITHM_AES, "AndroidKeyStore").run {
            init(spec)
            generateKey()
        }
    }

    private suspend fun prompt(activity: Activity, texts: BiometricTexts, cipher: Cipher): Cipher =
        suspendCancellableCoroutine { cont ->
            val cancel = CancellationSignal()
            cont.invokeOnCancellation { cancel.cancel() }
            val screenReader = activity.getSystemService(AccessibilityManager::class.java)?.isTouchExplorationEnabled == true
            val prompt = BiometricPrompt.Builder(activity)
                .setTitle(texts.title)
                .setSubtitle(texts.subtitle)
                .apply { texts.description?.let(::setDescription) }
                .setAllowedAuthenticators(BIOMETRIC_STRONG)
                // O Android exige este botão e fixa o lugar dele, no canto, onde o aviso do sensor sob a
                // tela o cobre. Onde o painel tem o X, ele fica invisível, e a descrição aponta o X; com o
                // leitor de tela ligado, o nome volta, para o botão ser anunciado. Nos outros, as linhas
                // vazias fazem o botão crescer para cima, e o texto sai de baixo do aviso.
                .setNegativeButton(
                    if (!PROMPT_HAS_CLOSE) texts.usePassword + "\n\n" else if (screenReader) texts.usePassword else INVISIBLE,
                    activity.mainExecutor,
                ) { _, _ ->
                    if (cont.isActive) cont.resumeWithException(BiometricCancelledException())
                }
                .build()
            prompt.authenticate(
                BiometricPrompt.CryptoObject(cipher),
                cancel,
                activity.mainExecutor,
                object : BiometricPrompt.AuthenticationCallback() {
                    override fun onAuthenticationSucceeded(result: BiometricPrompt.AuthenticationResult) {
                        val c = result.cryptoObject?.cipher
                        if (!cont.isActive) return
                        if (c == null) cont.resumeWithException(BiometricCancelledException()) else cont.resume(c)
                    }

                    override fun onAuthenticationError(errorCode: Int, errString: CharSequence) {
                        if (cont.isActive) cont.resumeWithException(BiometricCancelledException())
                    }
                },
            )
        }

    companion object {
        private const val SEALED = "biometric.sealed_kek"
        private const val TRANSFORMATION = "AES/GCM/NoPadding"
        private const val IV = 12

        /** Espaço de largura zero: com um texto em branco, o Android escreveria "Cancelar". */
        private const val INVISIBLE = "\u200B"
    }
}
