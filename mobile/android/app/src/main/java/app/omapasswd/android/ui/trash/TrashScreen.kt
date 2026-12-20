package app.omapasswd.android.ui.trash

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import androidx.lifecycle.ViewModel
import androidx.lifecycle.viewModelScope
import app.omapasswd.android.AppContainer
import app.omapasswd.android.R
import app.omapasswd.android.ui.components.StepScreen
import app.omapasswd.android.ui.vault.LocalSnackbar
import app.omapasswd.android.ui.vault.tell
import app.omapasswd.android.ui.vault.dateOf
import app.omapasswd.android.ui.vault.kindIcon
import app.omapasswd.ffi.TrashedItem
import kotlinx.coroutines.launch

class TrashViewModel(private val container: AppContainer) : ViewModel() {
    var items by mutableStateOf<List<TrashedItem>?>(null)
        private set

    init {
        viewModelScope.launch { container.client.events.itemsVersion.collect { reload() } }
    }

    private suspend fun reload() {
        items = runCatching { container.client.trash() }.getOrDefault(emptyList())
    }

    suspend fun restore(t: TrashedItem) {
        container.client.restoreItem(t.item.vaultId, t.item.id)
        reload()
    }
}

/** A Lixeira, em Ajustes (requisito "Apagar e Lixeira no celular"). */
@Composable
fun TrashScreen(container: AppContainer, vm: TrashViewModel, onBack: () -> Unit) {
    val snack = LocalSnackbar.current
    val scope = rememberCoroutineScope()
    val res = LocalContext.current.resources
    StepScreen(stringResource(R.string.trash_title), onBack = onBack, body = stringResource(R.string.trash_body)) {
        val list = vm.items ?: return@StepScreen
        if (list.isEmpty()) Text(stringResource(R.string.trash_empty), color = MaterialTheme.colorScheme.onSurfaceVariant)
        Column(verticalArrangement = Arrangement.spacedBy(4.dp)) {
            list.forEach { t ->
                Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
                    Icon(painterResource(kindIcon(t.item.kind)), contentDescription = null)
                    Column(Modifier.weight(1f).padding(horizontal = 12.dp)) {
                        Text(t.item.title, style = MaterialTheme.typography.bodyLarge)
                        Text(
                            stringResource(R.string.trash_deleted_at, t.item.detail, dateOf(t.deletedAt, container.clock)).trimStart(' ', '·'),
                            style = MaterialTheme.typography.bodySmall,
                            color = MaterialTheme.colorScheme.onSurfaceVariant,
                        )
                    }
                    TextButton(onClick = {
                        scope.launch {
                            runCatching { vm.restore(t) }.onSuccess {
                                snack.tell(res.getString(R.string.trash_restored, t.item.title))
                            }
                        }
                    }) { Text(stringResource(R.string.action_restore)) }
                }
            }
        }
    }
}
