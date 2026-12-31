package app.omapasswd.android.ui.vault

import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.runtime.snapshotFlow
import androidx.lifecycle.ViewModel
import androidx.lifecycle.viewModelScope
import app.omapasswd.android.AppContainer
import app.omapasswd.ffi.ItemKind
import app.omapasswd.ffi.ItemSummary
import app.omapasswd.ffi.VaultInfo
import kotlinx.coroutines.flow.collectLatest
import kotlinx.coroutines.flow.combine
import kotlinx.coroutines.launch

/** A lista do cofre escolhido, com busca e filtro (requisito "Cofre, busca e filtros"). */
class VaultViewModel(private val container: AppContainer) : ViewModel() {
    private val client get() = container.client

    var vaults by mutableStateOf(emptyList<VaultInfo>())
        private set
    var vaultId by mutableStateOf<String?>(container.prefs.getString(LAST_VAULT))
        private set
    var query by mutableStateOf("")
    var kind by mutableStateOf<ItemKind?>(null)
    var items by mutableStateOf(emptyList<ItemSummary>())
        private set
    var loaded by mutableStateOf(false)
        private set

    /** Convites de compartilhamento esperando aceite. */
    var invites by mutableStateOf(0)
        private set

    /** Há onde criar um item. */
    val canCreate get() = vaults.any { !it.readOnly }

    val vault: VaultInfo? get() = vaults.firstOrNull { it.vaultId == vaultId }

    init {
        viewModelScope.launch {
            combine(snapshotFlow { Triple(vaultId, query, kind) }, client.events.itemsVersion) { k, _ -> k }
                .collectLatest { reload() }
        }
    }

    fun select(id: String) {
        if (id == vaultId) return
        vaultId = id
        container.prefs.putString(LAST_VAULT, id)
        query = ""
        kind = null
    }

    private suspend fun reload() {
        val all = runCatching { client.vaults() }.getOrNull() ?: return
        vaults = all
        invites = runCatching { client.pendingShares().size }.getOrDefault(0)
        val current = vaultId?.takeIf { id -> all.any { it.vaultId == id } }
            ?: (all.firstOrNull { !it.shared } ?: all.firstOrNull())?.vaultId
        if (current != vaultId) {
            vaultId = current
            return // o snapshotFlow recarrega com o cofre certo
        }
        items = if (current == null) emptyList() else runCatching {
            client.listItems(current, query, listOfNotNull(kind))
        }.getOrDefault(emptyList())
        loaded = true
    }

    /** O segredo principal do item, para a cópia rápida. */
    suspend fun mainSecret(s: ItemSummary): String = client.field(s.vaultId, s.id, s.mainField!!)

    private companion object {
        const val LAST_VAULT = "vault.last"
    }
}
