package app.omapasswd.android.ui.settings

import android.app.Activity
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.lifecycle.ViewModel
import androidx.lifecycle.viewModelScope
import app.omapasswd.android.AppContainer
import app.omapasswd.android.platform.BiometricAvailability
import app.omapasswd.android.ui.enter.UiError
import app.omapasswd.android.ui.enter.biometricTexts
import app.omapasswd.ffi.AccountInfo
import app.omapasswd.ffi.DeviceInfo
import app.omapasswd.ffi.IntegrityInfo
import kotlinx.coroutines.launch

/** O resumo da Integridade na linha de Ajustes. */
enum class IntegritySummary { Ok, Due, Fork }

class SettingsViewModel(private val container: AppContainer) : ViewModel() {
    private val client get() = container.client
    private val lock get() = container.lockSettings

    var account by mutableStateOf<AccountInfo?>(null)
        private set
    var devices by mutableStateOf(emptyList<DeviceInfo>())
        private set
    var integrity by mutableStateOf<IntegrityInfo?>(null)
        private set
    var syncing by mutableStateOf(false)
        private set

    var onScreenOff by mutableStateOf(lock.onScreenOff)
        private set
    var onLeave by mutableStateOf(lock.onLeave)
        private set
    var inactivity by mutableStateOf(lock.inactivityMinutes)
        private set
    var clipboardSecs by mutableStateOf(container.clipboard.timeoutSecs)
        private set
    var breachCheck by mutableStateOf(container.watchtower.breachCheck)
        private set

    var biometric by mutableStateOf(false)
        private set

    /** Ligando a biometria: falta a senha mestra. */
    var askingPassword by mutableStateOf(false)
        private set
    var password by mutableStateOf("")
    var error by mutableStateOf<UiError?>(null)
        private set

    val biometricAvailable get() = container.biometric.availability() == BiometricAvailability.Available

    init {
        viewModelScope.launch {
            account = runCatching { client.account() }.getOrNull()
            devices = runCatching { client.devices() }.getOrDefault(emptyList())
            integrity = runCatching { client.integrity() }.getOrNull()
        }
        biometric = runCatching { client.biometricStatus().enabled }.getOrDefault(false) && container.biometric.isEnrolled()
    }

    val integritySummary: IntegritySummary
        get() {
            val v = integrity?.vaults.orEmpty()
            return when {
                v.any { it.fork != null || it.frozen } -> IntegritySummary.Fork
                v.any { it.needsComparison } -> IntegritySummary.Due
                else -> IntegritySummary.Ok
            }
        }

    fun syncNow() {
        if (syncing) return
        syncing = true
        viewModelScope.launch {
            runCatching { client.syncNow() }
            syncing = false
        }
    }

    fun screenOff(v: Boolean) {
        lock.onScreenOff = v
        onScreenOff = v
    }

    fun leave(v: Boolean) {
        lock.onLeave = v
        onLeave = v
    }

    fun inactivity(min: Long) {
        lock.inactivityMinutes = min
        inactivity = min
    }

    fun clipboard(secs: Long) {
        container.clipboard.timeoutSecs = secs
        clipboardSecs = secs
    }

    fun breach(v: Boolean) {
        container.watchtower.breachCheck = v
        breachCheck = v
    }

    fun biometricToggle(on: Boolean) {
        error = null
        if (on) {
            askingPassword = true
            return
        }
        askingPassword = false
        runCatching { client.disableBiometric() }
        container.biometric.clear()
        biometric = false
    }

    fun cancelBiometric() {
        askingPassword = false
        password = ""
    }

    fun enableBiometric(activity: Activity?) {
        val act = activity ?: return
        viewModelScope.launch {
            error = null
            try {
                val kek = client.enableBiometric(password)
                try {
                    container.biometric.enroll(act, biometricTexts(act), kek)
                } finally {
                    kek.fill(0)
                }
                container.biometricPolicy.passwordUsed()
                biometric = true
                askingPassword = false
            } catch (e: Exception) {
                runCatching { client.disableBiometric() }
                container.biometric.clear()
                error = UiError.Thrown(e)
            } finally {
                password = ""
            }
        }
    }
}
