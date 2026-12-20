package app.omapasswd.android.ui.share

import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.font.FontFamily
import androidx.lifecycle.ViewModel
import androidx.lifecycle.viewModelScope
import app.omapasswd.android.AppContainer
import app.omapasswd.android.R
import app.omapasswd.android.ui.components.ErrorText
import app.omapasswd.android.ui.components.PrimaryButton
import app.omapasswd.android.ui.components.StepScreen
import app.omapasswd.android.ui.enter.UiError
import app.omapasswd.android.ui.enter.errorText
import app.omapasswd.ffi.PendingShare
import kotlinx.coroutines.launch

class InvitesViewModel(private val container: AppContainer) : ViewModel() {
    var invites by mutableStateOf<List<Pair<PendingShare, String>>?>(null)
        private set
    var accepted by mutableStateOf<String?>(null)
        private set
    var error by mutableStateOf<UiError?>(null)
        private set

    init {
        viewModelScope.launch { reload() }
    }

    private suspend fun reload() {
        val c = container.client
        val names = runCatching { c.vaults() }.getOrDefault(emptyList()).associate { it.vaultId to it.name }
        invites = runCatching { c.pendingShares() }.getOrDefault(emptyList()).map { it to (names[it.vaultId] ?: it.vaultId) }
    }

    fun accept(s: PendingShare, name: String) {
        viewModelScope.launch {
            error = null
            try {
                container.client.acceptShare(s.vaultId, s.fingerprint)
                accepted = name
                reload()
            } catch (e: Exception) {
                error = UiError.Thrown(e)
            }
        }
    }
}

/** Os convites recebidos, a partir do menu de cofres. */
@Composable
fun InvitesScreen(vm: InvitesViewModel, onBack: () -> Unit) {
    StepScreen(stringResource(R.string.invites_title), onBack = onBack) {
        vm.accepted?.let { Note(stringResource(R.string.invites_accepted, it)) }
        ErrorText(vm.error?.let { errorText(it) })
        val list = vm.invites ?: return@StepScreen
        if (list.isEmpty()) Text(stringResource(R.string.invites_empty))
        list.forEach { (s, name) ->
            Column(Modifier.fillMaxWidth()) {
                Text(stringResource(R.string.invites_from, s.email, name), style = MaterialTheme.typography.bodyLarge)
                Text(stringResource(R.string.invites_fp, s.fingerprint), style = MaterialTheme.typography.bodySmall.copy(fontFamily = FontFamily.Monospace))
                if (s.keyChanged) Alert(stringResource(R.string.invites_key_changed, s.email))
                PrimaryButton(stringResource(R.string.invites_accept), { vm.accept(s, name) })
            }
        }
    }
}
