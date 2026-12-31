package app.omapasswd.android.ui.unlock

import android.app.Activity
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.lifecycle.ViewModel
import androidx.lifecycle.viewModelScope
import app.omapasswd.android.AppContainer
import app.omapasswd.android.R
import app.omapasswd.android.lock.LockReason
import app.omapasswd.android.platform.BiometricBlock
import app.omapasswd.android.platform.BiometricCancelledException
import app.omapasswd.android.platform.BiometricInvalidatedException
import app.omapasswd.android.platform.PROMPT_HAS_CLOSE
import app.omapasswd.android.ui.enter.UiError
import app.omapasswd.android.ui.enter.biometricTexts
import app.omapasswd.ffi.FfiException
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.launch

/** "Cofre travado": senha mestra com o atraso do `core`, ou biometria (D4). */
class LockedViewModel(private val container: AppContainer, private val onUnlocked: () -> Unit) : ViewModel() {
    private val client get() = container.client

    val email: String? = runCatching { client.account()?.email }.getOrNull()
    val reason: StateFlow<LockReason?> = container.autoLock.reason

    var password by mutableStateOf("")
    var busy by mutableStateOf(false)
        private set
    var error by mutableStateOf<UiError?>(null)
        private set

    /** Quanto falta para a próxima tentativa de senha, em ms. */
    var waitMs by mutableStateOf(0L)
        private set

    /** `null`: a biometria pode ser oferecida. */
    var biometricBlock by mutableStateOf<BiometricBlock?>(BiometricBlock.NotEnabled)
        private set

    /**
     * O pedido do sistema está (ou vai estar) na tela. Ele cobre a parte de
     * baixo, então a tela esconde o formulário até ele terminar.
     */
    var prompting by mutableStateOf(false)
        private set

    /** A biometria foi aceita e o cofre está abrindo. */
    var opening by mutableStateOf(false)
        private set

    /** O pedido automático da biometria já foi feito nesta tela. */
    private var prompted = false

    init {
        refreshWait()
        biometricBlock = container.biometricPolicy.block(client.biometricStatus())
        // Desde já, para o formulário não piscar antes do pedido automático.
        prompting = biometricBlock == null
    }

    fun refreshWait() {
        waitMs = runCatching { client.unlockWaitMs().toLong() }.getOrDefault(0L)
    }

    fun unlock() {
        if (busy || waitMs > 0 || password.isEmpty()) return
        busy = true
        error = null
        viewModelScope.launch {
            try {
                client.unlock(password)
                password = ""
                container.biometricPolicy.passwordUsed()
                done()
            } catch (_: FfiException.BadCredentials) {
                password = ""
                error = UiError.Text(R.string.unlock_wrong)
            } catch (e: FfiException.TooSoon) {
                waitMs = e.waitMs.toLong()
            } catch (e: Exception) {
                error = UiError.Thrown(e)
            } finally {
                refreshWait()
                busy = false
            }
        }
    }

    /** Pede a biometria sozinho uma vez, ao abrir a tela. */
    fun autoPrompt(activity: Activity?) {
        if (prompted) return
        prompted = true
        if (activity == null) prompting = false else unlockWithBiometric(activity)
    }

    fun unlockWithBiometric(activity: Activity) {
        if (busy || biometricBlock != null) return
        busy = true
        prompting = true
        error = null
        viewModelScope.launch {
            var unlocked = false
            try {
                val hint = if (PROMPT_HAS_CLOSE) R.string.biometric_close_hint else null
                val kek = container.biometric.unlock(activity, biometricTexts(activity, hint))
                opening = true
                try {
                    client.unlockWithKek(kek)
                } finally {
                    kek.fill(0)
                }
                unlocked = true
                done()
            } catch (_: BiometricCancelledException) {
                // Escolheu a senha.
            } catch (_: BiometricInvalidatedException) {
                dropBiometric()
                error = UiError.Text(R.string.biometric_invalidated)
            } catch (e: FfiException.PasswordRequired) {
                biometricBlock = BiometricBlock.PasswordExpired
                error = UiError.Thrown(e)
            } catch (_: FfiException.BadCredentials) {
                // O envelope não abre mais a chave de conta.
                dropBiometric()
                error = UiError.Text(R.string.biometric_invalidated)
            } catch (e: Exception) {
                error = UiError.Thrown(e)
            } finally {
                busy = false
                // Aberto o cofre, o formulário não reaparece enquanto a tela sai.
                if (!unlocked) {
                    opening = false
                    prompting = false
                }
            }
        }
    }

    private fun dropBiometric() {
        client.disableBiometric()
        container.biometric.clear()
        biometricBlock = BiometricBlock.NotEnabled
    }

    private fun done() {
        container.autoLock.unlocked()
        onUnlocked()
    }
}
