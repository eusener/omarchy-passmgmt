package app.omapasswd.android.ui.enter

import android.app.Activity
import androidx.annotation.StringRes
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.lifecycle.ViewModel
import androidx.lifecycle.viewModelScope
import app.omapasswd.android.AppContainer
import app.omapasswd.android.R
import app.omapasswd.android.platform.BiometricAvailability
import app.omapasswd.android.platform.BiometricTexts
import app.omapasswd.ffi.EmergencyKit
import app.omapasswd.ffi.EnterOutcome
import app.omapasswd.ffi.EnterRequest
import app.omapasswd.ffi.FfiException
import app.omapasswd.ffi.PairOffer
import app.omapasswd.ffi.RegisterRequest
import kotlinx.coroutines.launch

/** As três formas de entrar (D2). */
enum class Method { Pair, Kit, Invite }

sealed interface Step {
    data object Welcome : Step
    data object ScanPair : Step
    data class ConfirmPair(val offer: PairOffer) : Step
    data object KitForm : Step
    data object ScanKit : Step
    data object InviteForm : Step

    /** Conferir a impressão digital do servidor antes de mandar qualquer credencial. */
    data class Fingerprint(val fingerprint: String) : Step
    data object Password : Step
    data class ReplaceOther(val currentEmail: String?) : Step

    /** Conta criada: a Secret Key aparece antes de abrir o cofre vazio. */
    data class SaveKit(val kit: EmergencyKit) : Step
}

/** Um erro para mostrar: um texto fixo ou a exceção do FFI. */
sealed interface UiError {
    data class Text(@param:StringRes val id: Int) : UiError
    data class Thrown(val error: Throwable) : UiError
}

/**
 * A entrada no aparelho (requisito "Entrar no aparelho"). Nada é guardado em
 * disco até o FFI concluir: fechar o app no meio volta às boas-vindas.
 */
class EnterViewModel(private val container: AppContainer, private val onEntered: () -> Unit) : ViewModel() {
    private val client get() = container.client

    var step by mutableStateOf<Step>(Step.Welcome)
        private set
    var method by mutableStateOf(Method.Kit)
        private set
    var busy by mutableStateOf(false)
        private set
    var error by mutableStateOf<UiError?>(null)
        private set

    /** Cresce a cada leitura recusada: o leitor de QR recomeça. */
    var scanAttempt by mutableStateOf(0)
        private set

    var server by mutableStateOf("")
    var email by mutableStateOf("")
    var secretKey by mutableStateOf("")
    var invite by mutableStateOf("")
    var password by mutableStateOf("")
    var repeat by mutableStateOf("")
    var biometric by mutableStateOf(false)

    private var offer: PairOffer? = null
    private var fingerprint: String? = null

    val biometricAvailability: BiometricAvailability get() = container.biometric.availability()

    fun start(m: Method) {
        method = m
        error = null
        step = when (m) {
            Method.Pair -> Step.ScanPair
            Method.Kit -> Step.KitForm
            Method.Invite -> Step.InviteForm
        }
    }

    fun back() {
        error = null
        step = when (step) {
            Step.ScanKit, is Step.Fingerprint -> if (method == Method.Invite) Step.InviteForm else Step.KitForm
            Step.Password -> when (method) {
                Method.Pair -> Step.ScanPair
                Method.Kit -> Step.KitForm
                Method.Invite -> Step.InviteForm
            }
            else -> Step.Welcome.also { reset() }
        }
        password = ""
        repeat = ""
    }

    fun scanKit() {
        error = null
        step = Step.ScanKit
    }

    /** O QR de pareamento lido: o canal cifrado traz a conta e o servidor. */
    fun pairScanned(qr: String) = work {
        try {
            val o = client.pairJoin(qr)
            offer = o
            step = Step.ConfirmPair(o)
        } catch (_: FfiException.NotFound) {
            error = UiError.Text(R.string.qr_expired)
            scanAttempt++
        } catch (e: FfiException) {
            scanAttempt++
            throw e
        }
    }

    fun confirmPair(yes: Boolean) {
        if (yes) {
            step = Step.Password
        } else {
            reset()
            step = Step.Welcome
        }
    }

    fun kitScanned(text: String) = work {
        val kit = try {
            client.readKitQr(text)
        } catch (e: FfiException) {
            scanAttempt++
            throw e
        }
        server = kit.serverUrl
        email = kit.email
        secretKey = kit.secretKey
        step = Step.KitForm
        probe()
    }

    /** Continuar no formulário do Kit ou do convite: busca a impressão digital, sem credenciais. */
    fun formDone() = work { probe() }

    private suspend fun probe() {
        server = server.trim()
        email = email.trim()
        fingerprint = null
        step = Step.Fingerprint(client.probeServer(server))
    }

    fun fingerprintChecked(matches: Boolean) {
        val s = step as? Step.Fingerprint ?: return
        if (matches) {
            fingerprint = s.fingerprint
            step = Step.Password
        } else {
            reset()
            error = UiError.Text(R.string.fingerprint_refused)
            step = Step.Welcome
        }
    }

    fun submit(activity: Activity?) {
        if (method == Method.Invite && password != repeat) {
            error = UiError.Text(R.string.password_mismatch)
            return
        }
        work {
            val outcome = try {
                when (method) {
                    Method.Pair -> client.enterPaired(password, container.deviceName)
                    Method.Kit -> client.enter(EnterRequest(server, email, secretKey, password, fingerprint, container.deviceName))
                    Method.Invite -> client.register(RegisterRequest(server, invite, email, password, fingerprint, container.deviceName))
                }
            } catch (e: FfiException.InviteRejected) {
                password = ""
                repeat = ""
                step = Step.InviteForm
                throw e
            } catch (_: FfiException.NotFound) {
                // O pareamento venceu enquanto o usuário digitava.
                password = ""
                error = UiError.Text(R.string.qr_expired)
                step = Step.ScanPair
                return@work
            }
            settle(outcome, activity)
        }
    }

    fun replace(yes: Boolean, activity: Activity?) = work {
        if (yes) {
            settle(client.finishEnter(true), activity)
        } else {
            runCatching { client.finishEnter(false) }
            reset()
            step = Step.Welcome
        }
    }

    fun kitSaved() {
        reset()
        onEntered()
    }

    private suspend fun settle(outcome: EnterOutcome, activity: Activity?) {
        when (outcome) {
            is EnterOutcome.ReplaceOther -> step = Step.ReplaceOther(outcome.currentEmail)
            is EnterOutcome.Done -> {
                container.biometricPolicy.passwordUsed()
                if (biometric && activity != null) enrollBiometric(activity)
                if (method == Method.Invite) {
                    step = Step.SaveKit(client.emergencyKit(password))
                    password = ""
                    repeat = ""
                } else {
                    reset()
                    onEntered()
                }
            }
        }
    }

    private suspend fun enrollBiometric(activity: Activity) {
        try {
            val kek = client.enableBiometric(password)
            try {
                container.biometric.enroll(activity, biometricTexts(activity), kek)
            } finally {
                kek.fill(0)
            }
        } catch (_: Exception) {
            // Cancelada ou recusada: dá para ligar depois em Ajustes.
            client.disableBiometric()
            container.biometric.clear()
        }
    }

    private fun reset() {
        server = ""
        email = ""
        secretKey = ""
        invite = ""
        password = ""
        repeat = ""
        biometric = false
        offer = null
        fingerprint = null
    }

    private fun work(block: suspend () -> Unit) {
        if (busy) return
        busy = true
        error = null
        viewModelScope.launch {
            try {
                block()
            } catch (e: Exception) {
                error = UiError.Thrown(e)
            } finally {
                busy = false
            }
        }
    }

    override fun onCleared() {
        reset()
    }
}

fun biometricTexts(activity: Activity, @StringRes description: Int? = null) = BiometricTexts(
    activity.getString(R.string.biometric_prompt_title),
    activity.getString(R.string.biometric_prompt_subtitle),
    activity.getString(R.string.biometric_use_password),
    description?.let(activity::getString),
)
