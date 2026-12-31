package app.omapasswd.android.ui.vault

import androidx.compose.ui.focus.focusTarget
import app.omapasswd.android.ui.components.line
import app.omapasswd.android.ui.components.CardShadow
import app.omapasswd.android.ui.components.LockButton
import androidx.compose.material3.FilterChipDefaults
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.foundation.lazy.itemsIndexed
import app.omapasswd.android.ui.components.LayerCard
import app.omapasswd.android.ui.components.FilledField
import app.omapasswd.android.ui.components.ItemAvatar
import app.omapasswd.android.ui.components.Avatar
import app.omapasswd.ffi.IconHue
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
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
enum class NewKind(val label: Int, val icon: Int, val hue: IconHue, val kind: ItemKind?) {
    Login(R.string.kind_login, R.drawable.ctx_key_round, IconHue.NEUTRAL, ItemKind.LOGIN),
    Card(R.string.kind_card, R.drawable.ctx_credit_card, IconHue.GREEN, ItemKind.CARD),
    Note(R.string.kind_note, R.drawable.ctx_file_text, IconHue.NEUTRAL, ItemKind.SECURE_NOTE),
    Identity(R.string.kind_identity, R.drawable.ctx_id_card, IconHue.BLUE, ItemKind.IDENTITY),
    Totp(R.string.kind_totp, R.drawable.ctx_shield_check, IconHue.NEUTRAL, null),
    Wifi(R.string.kind_wifi, R.drawable.ctx_wifi, IconHue.CYAN, ItemKind.WIFI_NETWORK),
    Ssh(R.string.kind_ssh, R.drawable.ctx_terminal, IconHue.NEUTRAL, ItemKind.SSH_KEY),
    Password(R.string.kind_password, R.drawable.ctx_dices, IconHue.NEUTRAL, null),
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

/**
 * A tela principal do cofre, como nos mockups Main e Tablet. Com o detalhe ao
 * lado ([wide]), a lista fica solta sobre o fundo, sem cartão, e o "Novo item"
 * mora na barra lateral: é ela que muda [sheet].
 */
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
    wide: Boolean = false,
    newButton: Boolean = true,
    sheet: Boolean = false,
    onSheet: (Boolean) -> Unit = {},
) {
    val sync by container.client.events.state.collectAsStateWithLifecycle()
    val copy = rememberCopy(container)
    val scope = rememberCoroutineScope()
    val side = Modifier.padding(horizontal = 16.dp)
    // Ao voltar para a aba, o painel pede o foco para o primeiro que o aceite. Sem
    // este alvo seria a busca, e o teclado abriria sozinho.
    Box(Modifier.fillMaxSize().focusTarget()) {
        LazyColumn(
            Modifier.fillMaxSize().safeDrawingPadding(),
            contentPadding = PaddingValues(top = 16.dp, bottom = if (newButton) 96.dp else 16.dp),
            verticalArrangement = Arrangement.spacedBy(if (wide) 4.dp else 0.dp),
        ) {
            item { Box(side.padding(bottom = 16.dp)) { Header(vm, sync, container, onLock, onShare, onInvites) } }
            item { Box(side.padding(bottom = 16.dp)) { Search(vm) } }
            item { Filters(vm) }
            if (vm.loaded && vm.items.isEmpty()) {
                item {
                    LayerCard(side) {
                        Text(
                            stringResource(R.string.vault_empty),
                            style = MaterialTheme.typography.bodyMedium,
                            color = MaterialTheme.colorScheme.onSurfaceVariant,
                        )
                    }
                }
            }
            itemsIndexed(vm.items, key = { _, it -> it.vaultId + "/" + it.id }) { i, s ->
                val what = s.mainField?.let { stringResource(mainFieldLabel(it)) }
                ItemRow(
                    s,
                    first = i == 0,
                    last = i == vm.items.lastIndex,
                    loose = wide,
                    isSelected = s.selected(),
                    what = what,
                    onCopy = { if (what != null) scope.launch { runCatching { vm.mainSecret(s) }.onSuccess { copy(what, it) } } },
                    onOpen = { onOpen(s) },
                    modifier = side,
                )
            }
        }
        if (newButton && vm.canCreate) {
            // O botão limpa a semântica do texto: sem isto, o leitor de tela não diz nada.
            val label = stringResource(R.string.new_item)
            Box(Modifier.aboveKeyboard().fillMaxSize()) {
                ExtendedFloatingActionButton(
                    onClick = { onSheet(true) },
                    containerColor = MaterialTheme.colorScheme.primary,
                    contentColor = MaterialTheme.colorScheme.onPrimary,
                    icon = { Icon(painterResource(R.drawable.ic_add), contentDescription = null) },
                    text = { Text(label, style = MaterialTheme.typography.bodyLarge, fontWeight = FontWeight.Medium) },
                    modifier = Modifier.align(Alignment.BottomEnd).padding(16.dp).semantics { contentDescription = label },
                )
            }
        }
    }
    if (sheet && vm.canCreate) {
        val target = vm.vault?.takeIf { !it.readOnly }?.vaultId
        NewItemSheet(onDismiss = { onSheet(false) }, onPick = {
            onSheet(false)
            onNew(it, target)
        })
    }
}

/** Um item da lista: linha do cartão no celular, ou [loose] sobre o fundo ao lado do detalhe. */
@Composable
private fun ItemRow(
    s: ItemSummary,
    first: Boolean,
    last: Boolean,
    loose: Boolean,
    isSelected: Boolean,
    what: String?,
    onCopy: () -> Unit,
    onOpen: () -> Unit,
    modifier: Modifier,
) {
    val scheme = MaterialTheme.colorScheme
    val top = if (loose || first) 24.dp else 0.dp
    val bottom = if (loose || last) 24.dp else 0.dp
    val color = when {
        isSelected -> scheme.secondaryContainer
        loose -> Color.Transparent
        else -> scheme.cardLayer
    }
    Column(modifier.fillMaxWidth().clip(RoundedCornerShape(top, top, bottom, bottom)).background(color)) {
        if (!first && !loose) HorizontalDivider(color = scheme.line)
        Row(
            Modifier.fillMaxWidth().semantics { selected = isSelected }.clickable(onClick = onOpen).heightIn(min = 72.dp).padding(start = 12.dp, end = 4.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            ItemAvatar(s.icon)
            Column(Modifier.weight(1f).padding(start = 16.dp, end = 4.dp, top = 12.dp, bottom = 12.dp), verticalArrangement = Arrangement.spacedBy(4.dp)) {
                Text(s.title, style = MaterialTheme.typography.titleMedium, maxLines = 1, overflow = TextOverflow.Ellipsis)
                val detail = listOfNotNull(s.detail.ifEmpty { null }, if (s.hasTotp) "2FA" else null).joinToString(" · ")
                if (detail.isNotEmpty()) {
                    Text(detail, style = MaterialTheme.typography.bodyMedium, color = scheme.onSurfaceVariant, maxLines = 1, overflow = TextOverflow.Ellipsis)
                }
            }
            if (what != null) {
                IconButton(onClick = onCopy) {
                    Icon(
                        painterResource(R.drawable.ic_content_copy),
                        contentDescription = stringResource(R.string.copy_of, what.lowercase(), s.title),
                        tint = scheme.onSurfaceVariant,
                    )
                }
            }
        }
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
    Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
        Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(4.dp)) {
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
                    Icon(painterResource(R.drawable.ic_arrow_drop_down), contentDescription = stringResource(R.string.vault_switch), tint = MaterialTheme.colorScheme.onSurfaceVariant)
                }
                DropdownMenu(expanded = open, onDismissRequest = { open = false }, shape = MaterialTheme.shapes.large) {
                    vm.vaults.forEach { v ->
                        val note = when {
                            v.readOnly -> stringResource(R.string.vault_read_only)
                            v.shared -> stringResource(R.string.vault_shared)
                            else -> stringResource(R.string.vault_own)
                        }
                        DropdownMenuItem(
                            text = { Text(v.name, style = MaterialTheme.typography.bodyLarge) },
                            modifier = Modifier.padding(horizontal = 8.dp).clip(MaterialTheme.shapes.medium)
                                .background(if (v.vaultId == vm.vaultId) MaterialTheme.colorScheme.secondaryContainer else Color.Transparent),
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
                    HorizontalDivider(Modifier.padding(horizontal = 12.dp, vertical = 8.dp), color = MaterialTheme.colorScheme.outlineVariant)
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
        LockButton(onLock)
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
    FilledField(
        value = vm.query,
        onValueChange = { vm.query = it },
        placeholder = stringResource(R.string.vault_search),
        leadingIcon = { Icon(painterResource(R.drawable.ic_search), contentDescription = null, modifier = Modifier.padding(start = 12.dp)) },
        singleLine = true,
        shape = MaterialTheme.shapes.extraLarge,
        container = MaterialTheme.colorScheme.cardLayer,
        elevation = CardShadow,
    )
}

@Composable
private fun Filters(vm: VaultViewModel) {
    LazyRow(Modifier.fillMaxWidth().padding(bottom = 8.dp), contentPadding = PaddingValues(horizontal = 16.dp), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
        items(FILTERS) { (kind, label) ->
            FilterChip(
                selected = vm.kind == kind,
                onClick = { vm.kind = kind },
                label = { Text(stringResource(label)) },
                colors = FilterChipDefaults.filterChipColors(containerColor = MaterialTheme.colorScheme.cardLayer),
                border = FilterChipDefaults.filterChipBorder(enabled = true, selected = vm.kind == kind, borderColor = MaterialTheme.colorScheme.outlineVariant),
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
        // Com a fonte maior, quatro nomes não cabem lado a lado.
        val columns = if (LocalDensity.current.fontScale > 1.3f) 2 else 4
        LazyVerticalGrid(GridCells.Fixed(columns), Modifier.padding(16.dp).padding(bottom = 16.dp)) {
            items(NewKind.entries) { k ->
                Column(
                    Modifier.clip(RoundedCornerShape(16.dp)).clickable(role = Role.Button) { onPick(k) }.padding(vertical = 12.dp, horizontal = 4.dp),
                    horizontalAlignment = Alignment.CenterHorizontally,
                    verticalArrangement = Arrangement.spacedBy(8.dp),
                ) {
                    Avatar(k.icon, k.hue, 56.dp, MaterialTheme.shapes.large)
                    Text(stringResource(k.label), style = MaterialTheme.typography.labelMedium, maxLines = 2)
                }
            }
        }
        HorizontalDivider(Modifier.padding(bottom = 8.dp), color = Color.Transparent)
    }
}
