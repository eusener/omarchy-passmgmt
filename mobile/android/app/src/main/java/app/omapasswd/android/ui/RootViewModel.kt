package app.omapasswd.android.ui

import androidx.lifecycle.ViewModel
import androidx.lifecycle.ViewModelStore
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

    /** O aparelho foi revogado em outro dispositivo: só resta sair da conta. */
    Revoked,
    Locked,
    Unlocked,
}

/** Decide o portão de entrada do app e o refaz a cada volta ao app e a cada trava. */
class RootViewModel(private val container: AppContainer) : ViewModel() {
    private val _gate = MutableStateFlow<Gate?>(null)
    val gate: StateFlow<Gate?> = _gate.asStateFlow()

    /** Na entrada: o portão fica nela até o usuário terminar (a Secret Key da conta nova). */
    private var entering = false

    /**
     * Os ViewModels de cada portão. Sobrevivem a girar a tela e somem ao trocar
     * de portão: travar descarta tudo o que as abas decifraram (D5).
     */
    private val stores = mutableMapOf<Gate, ViewModelStore>()

    fun store(gate: Gate): ViewModelStore = stores.getOrPut(gate) { ViewModelStore() }

    init {
        viewModelScope.launch {
            container.client.events.state.distinctUntilChangedBy { it.status }.collect { refresh() }
        }
    }

    fun refresh() {
        viewModelScope.launch { show(withContext(container.io) { compute() }) }
    }

    /** A entrada terminou: o cofre já está destravado. */
    fun entered() {
        entering = false
        refresh()
    }

    /** O cofre destravou na tela "Cofre travado". */
    fun unlocked() = refresh()

    private fun show(gate: Gate) {
        if (gate == Gate.NoAccount) entering = true
        stores.keys.filter { it != gate }.forEach { stores.remove(it)?.clear() }
        _gate.value = gate
    }

    override fun onCleared() {
        stores.values.forEach { it.clear() }
        stores.clear()
    }

    /** "Entrar de novo" depois da selagem ilegível: vai para a entrada. */
    fun reenter() = show(Gate.NoAccount)

    private suspend fun compute(): Gate {
        if (entering) return Gate.NoAccount
        val secure = container.deviceSecurity.isDeviceSecure()
        val account = try {
            container.client.account()
        } catch (_: FfiException.DeviceUnreadable) {
            return if (_gate.value == Gate.NoAccount) Gate.NoAccount else Gate.ScreenLockRemoved
        }
        return when {
            account == null && !secure -> Gate.NoScreenLock
            account == null -> Gate.NoAccount
            account.revoked -> Gate.Revoked
            !secure -> Gate.ScreenLockRemoved
            container.client.isUnlocked() -> Gate.Unlocked
            else -> Gate.Locked
        }
    }
}
