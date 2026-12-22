package app.omapasswd.android.fake

import android.app.Activity
import app.omapasswd.android.platform.BiometricAvailability
import app.omapasswd.android.platform.BiometricCancelledException
import app.omapasswd.android.platform.BiometricGate
import app.omapasswd.android.platform.BiometricInvalidatedException
import app.omapasswd.android.platform.BiometricTexts

/** A biometria do aparelho, sem Keystore: o teste decide o que o sensor responde. */
class FakeBiometricGate(var availability: BiometricAvailability = BiometricAvailability.Available) : BiometricGate {
    private var kek: ByteArray? = null

    /** Uma digital nova foi cadastrada: a chave do Keystore não abre mais. */
    var invalidated = false

    /** O usuário cancela o próximo pedido. */
    var cancel = false
    /** O pedido fica na tela até o teste completar. */
    var hold: kotlinx.coroutines.CompletableDeferred<Unit>? = null
    var prompts = 0
        private set

    /** Guarda a KEK como se o usuário tivesse tocado o sensor ao ativar. */
    fun store(kek: ByteArray) {
        this.kek = kek.copyOf()
    }

    override fun availability() = availability
    override fun isEnrolled() = kek != null

    override suspend fun enroll(activity: Activity, texts: BiometricTexts, kek: ByteArray) {
        prompts++
        if (cancel) throw BiometricCancelledException()
        this.kek = kek.copyOf()
        invalidated = false
    }

    override suspend fun unlock(activity: Activity, texts: BiometricTexts): ByteArray {
        if (invalidated) throw BiometricInvalidatedException()
        prompts++
        hold?.await()
        if (cancel) throw BiometricCancelledException()
        return kek?.copyOf() ?: throw BiometricInvalidatedException()
    }

    override fun clear() {
        kek = null
    }
}
