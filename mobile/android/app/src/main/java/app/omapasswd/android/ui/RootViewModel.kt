package app.omapasswd.android.ui

import androidx.lifecycle.ViewModel
import androidx.lifecycle.viewModelScope
import app.omapasswd.android.AppContainer
import app.omapasswd.ffi.FfiException
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.distinctUntilChangedBy
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

/** O que a primeira tela mostra. */
enum class Gate {
    /** Sem PIN, padrão nem senha: não dá para entrar (D3). */
    NoScreenLock,

    /** Há conta, mas a Secret Key guardada não abre mais (D3). */
    ScreenLockRemoved,
    NoAccount,
    Locked,
    Unlocked,
}

/** Decide o portão de entrada do app e o refaz a cada volta ao app e a cada trava. */
class RootViewModel(private val container: AppContainer) : ViewModel() {
    private val _gate = MutableStateFlow<Gate?>(null)
    val gate: StateFlow<Gate?> = _gate.asStateFlow()

    init {
        viewModelScope.launch {
            container.client.events.state.distinctUntilChangedBy { it.status }.collect { refresh() }
        }
    }

    fun refresh() {
        viewModelScope.launch { _gate.value = withContext(container.io) { compute() } }
    }

    /** "Entrar de novo" depois da selagem ilegível: vai para a entrada. */
    fun reenter() {
        _gate.value = Gate.NoAccount
    }

    private suspend fun compute(): Gate {
        val secure = container.deviceSecurity.isDeviceSecure()
        val account = try {
            container.client.account()
        } catch (_: FfiException.DeviceUnreadable) {
            return if (_gate.value == Gate.NoAccount) Gate.NoAccount else Gate.ScreenLockRemoved
        }
        return when {
            account == null && !secure -> Gate.NoScreenLock
            account == null -> Gate.NoAccount
            !secure -> Gate.ScreenLockRemoved
            container.client.isUnlocked() -> Gate.Unlocked
            else -> Gate.Locked
        }
    }
}
