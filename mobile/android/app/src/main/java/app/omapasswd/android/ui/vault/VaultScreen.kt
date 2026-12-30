package app.omapasswd.android.ui.vault

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawingPadding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.grid.GridCells
import androidx.compose.foundation.lazy.grid.LazyVerticalGrid
import androidx.compose.foundation.lazy.grid.items
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.ExtendedFloatingActionButton
import androidx.compose.material3.FilterChip
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.BottomSheetDefaults
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.Text
import androidx.compose.material3.TextField
import androidx.compose.material3.TextFieldDefaults
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import app.omapasswd.android.AppContainer
import app.omapasswd.android.R
import app.omapasswd.android.ui.components.aboveKeyboard
import app.omapasswd.android.ui.components.cardLayer
import app.omapasswd.ffi.ItemKind
import app.omapasswd.ffi.ItemSummary
import app.omapasswd.ffi.SyncState
import app.omapasswd.ffi.SyncStatus
import kotlinx.coroutines.launch

/** O que o "Novo item" oferece. */
enum class NewKind(val label: Int, val icon: Int, val kind: ItemKind?) {
    Login(R.string.kind_login, R.drawable.ic_key, ItemKind.LOGIN),
    Card(R.string.kind_card, R.drawable.ic_credit_card, ItemKind.CARD),
    Note(R.string.kind_note, R.drawable.ic_description, ItemKind.SECURE_NOTE),
    Identity(R.string.kind_identity, R.drawable.ic_badge, ItemKind.IDENTITY),
    Totp(R.string.kind_totp, R.drawable.ic_pin, null),
    Wifi(R.string.kind_wifi, R.drawable.ic_wifi, ItemKind.WIFI_NETWORK),
    Ssh(R.string.kind_ssh, R.drawable.ic_terminal, ItemKind.SSH_KEY),
    Password(R.string.kind_password, R.drawable.ic_password, null),
}

private val FILTERS = listOf(
    null to R.string.filter_all,
    ItemKind.LOGIN to R.string.filter_logins,
    ItemKind.PASSKEY to R.string.filter_passkeys,
    ItemKind.CARD to R.string.filter_cards,
    ItemKind.IDENTITY to R.string.filter_identities,
    ItemKind.SECURE_NOTE to R.string.filter_notes,
    ItemKind.WIFI_NETWORK to R.string.filter_wifi,
    ItemKind.SSH_KEY to R.string.filter_ssh,
)

/** A tela principal do cofre, como no mockup Main. */
@Composable
fun VaultScreen(
    container: AppContainer,
    vm: VaultViewModel,
    onOpen: (ItemSummary) -> Unit,
    onNew: (NewKind, String?) -> Unit,
    onLock: () -> Unit,
    onShare: (String) -> Unit = {},
    onInvites: () -> Unit = {},
    selected: ItemSummary.() -> Boolean = { false },
) {
    val sync by container.client.events.state.collectAsStateWithLifecycle()
    val copy = rememberCopy(container)
    val scope = rememberCoroutineScope()
    var sheet by remember { mutableStateOf(false) }
    Box(Modifier.fillMaxSize()) {
        LazyColumn(
            Modifier.fillMaxSize().safeDrawingPadding(),
            contentPadding = PaddingValues(start = 16.dp, end = 16.dp, top = 16.dp, bottom = 96.dp),
            verticalArrangement = Arrangement.spacedBy(2.dp),
        ) {
            item { Header(vm, sync, container, onLock, onShare, onInvites) }
            item { Search(vm) }
            item { Filters(vm) }
            if (vm.loaded && vm.items.isEmpty()) {
                item {
                    Text(
                        stringResource(R.string.vault_empty),
                        style = MaterialTheme.typography.bodyMedium,
                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                        modifier = Modifier.fillMaxWidth().padding(48.dp),
                    )
                }
            }
            items(vm.items, key = { it.vaultId + "/" + it.id }) { s ->
                val i = vm.items.indexOf(s)
                val n = vm.items.size
                val shape = when {
                    n == 1 -> RoundedCornerShape(24.dp)
                    i == 0 -> RoundedCornerShape(24.dp, 24.dp, 8.dp, 8.dp)
                    i == n - 1 -> RoundedCornerShape(8.dp, 8.dp, 24.dp, 24.dp)
                    else -> RoundedCornerShape(8.dp)
                }
                val what = s.mainField?.let { stringResource(mainFieldLabel(it)) }
                val isSelected = s.selected()
                Row(
                    Modifier.fillMaxWidth().clip(shape)
                        .background(if (isSelected) MaterialTheme.colorScheme.secondaryContainer else MaterialTheme.colorScheme.cardLayer)
                        .semantics { this.selected = isSelected }
                        .clickable { onOpen(s) }.padding(start = 16.dp, end = 4.dp),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    val (bg, fg) = kindColors(s.kind)
                    Box(Modifier.size(40.dp).clip(RoundedCornerShape(8.dp)).background(bg), contentAlignment = Alignment.Center) {
                        Icon(painterResource(kindIcon(s.kind)), contentDescription = null, tint = fg, modifier = Modifier.size(24.dp))
                    }
                    Column(Modifier.weight(1f).padding(horizontal = 16.dp, vertical = 12.dp)) {
                        Text(s.title, style = MaterialTheme.typography.titleMedium, maxLines = 1, overflow = TextOverflow.Ellipsis)
                        val detail = listOfNotNull(s.detail.ifEmpty { null }, if (s.hasTotp) "2FA" else null).joinToString(" · ")
                        if (detail.isNotEmpty()) {
                            Text(detail, style = MaterialTheme.typography.bodyMedium, color = MaterialTheme.colorScheme.onSurfaceVariant, maxLines = 1, overflow = TextOverflow.Ellipsis)
                        }
                    }
                    if (what != null) {
                        IconButton(onClick = { scope.launch { runCatching { vm.mainSecret(s) }.onSuccess { copy(what, it) } } }) {
                            Icon(
                                painterResource(R.drawable.ic_content_copy),
                                contentDescription = stringResource(R.string.copy_of, what.lowercase(), s.title),
                            )
                        }
                    } else {
                        Spacer(Modifier.width(48.dp))
                    }
                }
            }
        }
        val writable = vm.vaults.filter { !it.readOnly }
        if (writable.isNotEmpty()) {
            // O botão limpa a semântica do texto: sem isto, o leitor de tela não diz nada.
            val label = stringResource(R.string.new_item)
            Box(Modifier.aboveKeyboard().fillMaxSize()) {
                ExtendedFloatingActionButton(
                    onClick = { sheet = true },
                    icon = { Icon(painterResource(R.drawable.ic_add), contentDescription = null) },
                    text = { Text(stringResource(R.string.new_item)) },
                    modifier = Modifier.align(Alignment.BottomEnd).padding(16.dp).semantics { contentDescription = label },
                )
            }
        }
    }
    if (sheet) {
        val target = vm.vault?.takeIf { !it.readOnly }?.vaultId
        NewItemSheet(onDismiss = { sheet = false }, onPick = {
            sheet = false
            onNew(it, target)
        })
    }
}

@Composable
private fun Header(
    vm: VaultViewModel,
    sync: SyncState,
    container: AppContainer,
    onLock: () -> Unit,
    onShare: (String) -> Unit,
    onInvites: () -> Unit,
) {
    var open by remember { mutableStateOf(false) }
    Row(Modifier.fillMaxWidth().padding(bottom = 8.dp), verticalAlignment = Alignment.CenterVertically) {
        Column(Modifier.weight(1f)) {
            Box {
                Row(
                    Modifier.clip(RoundedCornerShape(8.dp)).clickable(role = Role.Button, onClickLabel = stringResource(R.string.vault_switch)) { open = true }
                        .heightIn(min = 48.dp),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    Text(
                        vm.vault?.name ?: "",
                        style = MaterialTheme.typography.headlineLarge,
                        modifier = Modifier.semantics { heading() },
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis,
                    )
                    Icon(painterResource(R.drawable.ic_arrow_drop_down), contentDescription = stringResource(R.string.vault_switch))
                }
                DropdownMenu(expanded = open, onDismissRequest = { open = false }) {
                    vm.vaults.forEach { v ->
                        val note = when {
                            v.readOnly -> stringResource(R.string.vault_read_only)
                            v.shared -> stringResource(R.string.vault_shared)
                            else -> stringResource(R.string.vault_own)
                        }
                        DropdownMenuItem(
                            text = { Text(v.name) },
                            trailingIcon = { Text(note, style = MaterialTheme.typography.labelMedium, color = MaterialTheme.colorScheme.onSurfaceVariant) },
                            leadingIcon = if (v.shared) {
                                { Icon(painterResource(R.drawable.ic_group), contentDescription = null) }
                            } else {
                                null
                            },
                            onClick = {
                                open = false
                                vm.select(v.vaultId)
                            },
                        )
                    }
                    HorizontalDivider()
                    vm.vaultId?.let { id ->
                        DropdownMenuItem(
                            text = { Text(stringResource(R.string.share_menu)) },
                            leadingIcon = { Icon(painterResource(R.drawable.ic_person_add), contentDescription = null) },
                            onClick = {
                                open = false
                                onShare(id)
                            },
                        )
                    }
                    if (vm.invites > 0) {
                        DropdownMenuItem(
                            text = { Text(stringResource(R.string.invites_menu, vm.invites)) },
                            leadingIcon = { Icon(painterResource(R.drawable.ic_mail), contentDescription = null) },
                            onClick = {
                                open = false
                                onInvites()
                            },
                        )
                    }
                }
            }
            SyncLine(vm, sync, container)
        }
        IconButton(onClick = onLock) {
            Icon(painterResource(R.drawable.ic_lock), contentDescription = stringResource(R.string.action_lock))
        }
    }
}

@Composable
private fun SyncLine(vm: VaultViewModel, sync: SyncState, container: AppContainer) {
    val count = vm.vault?.itemCount?.toInt() ?: 0
    val countText = stringResource(if (count == 1) R.string.vault_count_one else R.string.vault_count_many, count)
    val at = sync.lastSyncAt?.let { timeOf(it, container.clock) }
    val (state, bad) = when (sync.status) {
        SyncStatus.IDLE -> (at?.let { stringResource(R.string.sync_idle, it) } ?: stringResource(R.string.sync_idle_never)) to false
        SyncStatus.SYNCING -> stringResource(R.string.sync_syncing) to false
        SyncStatus.OFFLINE -> (at?.let { stringResource(R.string.sync_offline, it) } ?: stringResource(R.string.sync_offline_never)) to true
        SyncStatus.ERROR -> stringResource(R.string.sync_error, sync.message ?: "") to true
        SyncStatus.UPGRADE_REQUIRED -> stringResource(R.string.sync_upgrade) to true
        SyncStatus.REVOKED -> stringResource(R.string.sync_revoked) to true
        SyncStatus.LOCKED -> "" to false
    }
    val dot = if (bad) MaterialTheme.colorScheme.error else MaterialTheme.colorScheme.primary
    Row(verticalAlignment = Alignment.CenterVertically) {
        Box(Modifier.size(8.dp).clip(CircleShape).background(dot))
        Text(
            listOf(countText, state).filter { it.isNotEmpty() }.joinToString(" · "),
            style = MaterialTheme.typography.bodyMedium,
            color = if (bad) MaterialTheme.colorScheme.error else MaterialTheme.colorScheme.onSurfaceVariant,
            modifier = Modifier.padding(start = 8.dp),
        )
    }
}

@Composable
private fun Search(vm: VaultViewModel) {
    TextField(
        value = vm.query,
        onValueChange = { vm.query = it },
        placeholder = { Text(stringResource(R.string.vault_search)) },
        leadingIcon = { Icon(painterResource(R.drawable.ic_search), contentDescription = null) },
        singleLine = true,
        shape = RoundedCornerShape(24.dp),
        colors = TextFieldDefaults.colors(
            focusedIndicatorColor = Color.Transparent,
            unfocusedIndicatorColor = Color.Transparent,
            focusedContainerColor = MaterialTheme.colorScheme.surfaceContainerHighest,
            unfocusedContainerColor = MaterialTheme.colorScheme.surfaceContainerHighest,
        ),
        modifier = Modifier.fillMaxWidth().padding(vertical = 8.dp),
    )
}

@Composable
private fun Filters(vm: VaultViewModel) {
    LazyRow(Modifier.fillMaxWidth().padding(bottom = 8.dp), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
        items(FILTERS) { (kind, label) ->
            FilterChip(
                selected = vm.kind == kind,
                onClick = { vm.kind = kind },
                label = { Text(stringResource(label)) },
                leadingIcon = if (vm.kind == kind) {
                    { Icon(painterResource(R.drawable.ic_check), contentDescription = null, modifier = Modifier.size(16.dp)) }
                } else {
                    null
                },
            )
        }
    }
}

@OptIn(ExperimentalMaterial3Api::class)
@Composable
private fun NewItemSheet(onDismiss: () -> Unit, onPick: (NewKind) -> Unit) {
    // A alça padrão tem 32 dp de largura: abaixo do alvo de toque de 48 dp.
    ModalBottomSheet(onDismissRequest = onDismiss, dragHandle = { BottomSheetDefaults.DragHandle(width = 48.dp) }) {
        Text(
            stringResource(R.string.new_item),
            style = MaterialTheme.typography.headlineSmall,
            modifier = Modifier.padding(horizontal = 24.dp).semantics { heading() },
        )
        LazyVerticalGrid(GridCells.Fixed(4), Modifier.padding(16.dp).padding(bottom = 16.dp)) {
            items(NewKind.entries) { k ->
                val kind = k.kind
                val (bg, fg) = if (kind != null) kindColors(kind) else MaterialTheme.colorScheme.primaryContainer to MaterialTheme.colorScheme.onPrimaryContainer
                Column(
                    Modifier.clip(RoundedCornerShape(16.dp)).clickable(role = Role.Button) { onPick(k) }.padding(vertical = 12.dp, horizontal = 4.dp),
                    horizontalAlignment = Alignment.CenterHorizontally,
                    verticalArrangement = Arrangement.spacedBy(8.dp),
                ) {
                    Box(Modifier.size(56.dp).clip(RoundedCornerShape(16.dp)).background(bg), contentAlignment = Alignment.Center) {
                        Icon(painterResource(k.icon), contentDescription = null, tint = fg)
                    }
                    Text(stringResource(k.label), style = MaterialTheme.typography.labelMedium, maxLines = 2)
                }
            }
        }
        HorizontalDivider(Modifier.padding(bottom = 8.dp), color = Color.Transparent)
    }
}
