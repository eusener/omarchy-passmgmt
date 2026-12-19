package app.omapasswd.android.data

import app.omapasswd.ffi.LockReason
import app.omapasswd.ffi.SyncListener
import app.omapasswd.ffi.SyncState
import app.omapasswd.ffi.SyncStatus
import kotlinx.coroutines.flow.MutableSharedFlow
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.SharedFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asSharedFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.update

/**
 * Recebe os avisos do laço de sync (que chegam de uma thread do Rust) e os
 * expõe como flows para os ViewModels.
 */
class ClientEvents : SyncListener {
    private val _state = MutableStateFlow(SyncState(SyncStatus.LOCKED, null, null))
    val state: StateFlow<SyncState> = _state.asStateFlow()

    private val _itemsVersion = MutableStateFlow(0L)

    /** Cresce a cada mudança de itens: as listas recarregam quando ele muda. */
    val itemsVersion: StateFlow<Long> = _itemsVersion.asStateFlow()

    private val _locked = MutableSharedFlow<LockReason>(extraBufferCapacity = 8)

    /** O cofre travou por conta própria (a senha mudou em outro aparelho). */
    val locked: SharedFlow<LockReason> = _locked.asSharedFlow()

    override fun onState(state: SyncState) {
        _state.value = state
    }

    override fun onItemsChanged() {
        _itemsVersion.update { it + 1 }
    }

    override fun onLocked(reason: LockReason) {
        _locked.tryEmit(reason)
    }
}
