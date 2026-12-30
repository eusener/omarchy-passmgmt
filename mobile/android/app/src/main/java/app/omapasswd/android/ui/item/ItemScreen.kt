package app.omapasswd.android.ui.item

import android.provider.Settings
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawingPadding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Card
import androidx.compose.material3.CardDefaults
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.unit.dp
import app.omapasswd.android.AppContainer
import app.omapasswd.android.R
import app.omapasswd.android.platform.rememberFilePicker
import app.omapasswd.android.ui.components.ErrorText
import app.omapasswd.android.ui.components.cardLayer
import app.omapasswd.android.ui.enter.errorText
import app.omapasswd.android.ui.theme.LocalExtraColors
import app.omapasswd.android.ui.vault.LocalSnackbar
import app.omapasswd.android.ui.vault.tell
import app.omapasswd.android.ui.vault.kindColors
import app.omapasswd.android.ui.vault.kindIcon
import app.omapasswd.android.ui.vault.kindLabel
import app.omapasswd.android.ui.vault.offerUndo
import app.omapasswd.android.ui.vault.rememberCopy
import app.omapasswd.ffi.AttachmentInfo
import app.omapasswd.ffi.FieldKind
import app.omapasswd.ffi.IdentityData
import app.omapasswd.ffi.ItemData
import app.omapasswd.ffi.ItemKind
import app.omapasswd.ffi.ItemRecord
import app.omapasswd.ffi.WifiSecurity
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch

/** O detalhe do item, como no mockup Item (requisito "Detalhe do item"). */
@Composable
fun ItemScreen(
    container: AppContainer,
    vm: ItemViewModel,
    onBack: () -> Unit,
    onGone: () -> Unit,
    onEdit: () -> Unit,
    onOpenSecurity: () -> Unit,
    showBack: Boolean = true,
) {
    val item = vm.item
    val copy = rememberCopy(container)
    val snack = LocalSnackbar.current
    val scope = rememberCoroutineScope()
    val res = LocalContext.current.resources
    val picker = rememberFilePicker(onLeave = container.autoLock::expectExit)
    // Só com o detalhe na frente: com a edição aberta por cima, esta tela não
    // está composta, e o que o usuário digita fica como está.
    LaunchedEffect(vm.goneTitle) {
        val title = vm.goneTitle ?: return@LaunchedEffect
        if (!vm.stillGone()) return@LaunchedEffect
        // O aviso sobrevive à tela: o escopo é o do app.
        container.appScope.launch { snack.tell(res.getString(R.string.item_gone, title)) }
        onGone()
    }
    Column(Modifier.fillMaxSize().safeDrawingPadding().imePadding()) {
        Row(Modifier.fillMaxWidth().padding(4.dp), verticalAlignment = Alignment.CenterVertically) {
            if (showBack) {
                IconButton(onClick = onBack) {
                    Icon(painterResource(R.drawable.ic_arrow_back), contentDescription = stringResource(R.string.action_back))
                }
            } else {
                Box(Modifier.size(48.dp))
            }
            Box(Modifier.weight(1f))
            if (item != null && !vm.readOnly) {
                IconButton(onClick = onEdit) {
                    Icon(painterResource(R.drawable.ic_edit), contentDescription = stringResource(R.string.action_edit))
                }
                var menu by remember { mutableStateOf(false) }
                Box {
                    IconButton(onClick = { menu = true }) {
                        Icon(painterResource(R.drawable.ic_more_vert), contentDescription = stringResource(R.string.action_more))
                    }
                    DropdownMenu(expanded = menu, onDismissRequest = { menu = false }) {
                        DropdownMenuItem(
                            text = { Text(stringResource(R.string.action_delete)) },
                            leadingIcon = { Icon(painterResource(R.drawable.ic_delete), contentDescription = null) },
                            onClick = {
                                menu = false
                                // O aviso sobrevive à tela: o escopo é o do app.
                                container.appScope.launch {
                                    runCatching { vm.delete() }.onSuccess {
                                        onBack()
                                        snack.offerUndo(res.getString(R.string.item_deleted, item.title), res.getString(R.string.action_undo)) {
                                            runCatching { vm.undoDelete() }
                                        }
                                    }
                                }
                            },
                        )
                    }
                }
            }
        }
        if (item == null) {
            ErrorText(vm.error?.let { errorText(it) })
            return@Column
        }
        Column(
            Modifier.fillMaxSize().verticalScroll(rememberScrollState()).padding(horizontal = 16.dp).padding(bottom = 32.dp),
            verticalArrangement = Arrangement.spacedBy(16.dp),
        ) {
            Title(item)
            if (vm.readOnly) Banner(stringResource(R.string.item_read_only), warn = false)
            val totp = vm.totp
            if (totp?.clockWarning == true) Banner(stringResource(R.string.totp_clock), warn = true)
            if (vm.warnings.breaches > 0) {
                Banner(stringResource(R.string.warn_breached, vm.warnings.breaches.toInt()), warn = true, action = stringResource(R.string.warn_open_security), onAction = onOpenSecurity)
            } else if (vm.warnings.reusedIn > 1) {
                Banner(stringResource(R.string.warn_reused, vm.warnings.reusedIn), warn = true, action = stringResource(R.string.warn_open_security), onAction = onOpenSecurity)
            } else if (vm.warnings.weak) {
                Banner(stringResource(R.string.warn_weak), warn = true, action = stringResource(R.string.warn_open_security), onAction = onOpenSecurity)
            }
            Fields(item, copy)
            if (totp != null) TotpBlock(vm, copy)
            if (item.notes.isNotEmpty()) Group { Field(stringResource(R.string.field_notes), item.notes, copy = copy) }
            item.fields.filter { it.value.isNotEmpty() }.takeIf { it.isNotEmpty() }?.let { custom ->
                Group {
                    custom.forEach { f -> Field(f.label, f.value, secret = f.kind == FieldKind.HIDDEN, copy = copy) }
                }
            }
            Attachments(
                item.attachments,
                readOnly = vm.readOnly,
                busy = vm.busy,
                onAttach = { picker.pick(vm::attach) },
                onOpen = { att ->
                    scope.launch {
                        vm.decrypt(att)?.let { f -> if (!picker.openWith(f, att.mimeType)) vm.noApp() }
                    }
                },
                onSave = { att ->
                    picker.create(att.fileName, att.mimeType) { fd ->
                        vm.saveTo(att, fd) { scope.launch { snack.tell(res.getString(R.string.attach_saved)) } }
                    }
                },
                onRemove = vm::removeAttachment,
            )
            vm.tooLarge?.let { ErrorText(stringResource(R.string.attach_too_large, android.text.format.Formatter.formatShortFileSize(LocalContext.current, it))) }
            ErrorText(vm.error?.let { errorText(it) })
        }
    }
}

@Composable
private fun Title(item: ItemRecord) {
    val kind = kindOf(item.data)
    Row(verticalAlignment = Alignment.CenterVertically, modifier = Modifier.padding(vertical = 8.dp)) {
        val (bg, fg) = kindColors(kind)
        Box(Modifier.size(56.dp).clip(RoundedCornerShape(16.dp)).background(bg), contentAlignment = Alignment.Center) {
            Icon(painterResource(kindIcon(kind)), contentDescription = null, tint = fg)
        }
        Column(Modifier.padding(start = 16.dp)) {
            Text(item.title, style = MaterialTheme.typography.headlineMedium, modifier = Modifier.semantics { heading() })
            val pending = if (item.pending) " · " + stringResource(R.string.item_pending) else ""
            Text(stringResource(kindLabel(kind)) + pending, style = MaterialTheme.typography.bodyMedium, color = MaterialTheme.colorScheme.onSurfaceVariant)
        }
    }
}

fun kindOf(data: ItemData): ItemKind = when (data) {
    is ItemData.Login -> ItemKind.LOGIN
    is ItemData.Card -> ItemKind.CARD
    is ItemData.Identity -> ItemKind.IDENTITY
    is ItemData.SshKey -> ItemKind.SSH_KEY
    is ItemData.WifiNetwork -> ItemKind.WIFI_NETWORK
    is ItemData.Passkey -> ItemKind.PASSKEY
    ItemData.SecureNote -> ItemKind.SECURE_NOTE
    ItemData.Document -> ItemKind.DOCUMENT
}

@Composable
private fun Fields(item: ItemRecord, copy: (String, String) -> Unit) {
    when (val d = item.data) {
        is ItemData.Login -> Group {
            Field(stringResource(R.string.field_username), d.username, copy = copy)
            Field(stringResource(R.string.field_password), d.password, secret = true, copy = copy)
            d.urls.forEach { Field(stringResource(R.string.field_website), it.url, copy = copy) }
        }
        is ItemData.Card -> Group {
            Field(stringResource(R.string.field_holder), d.card.holder, copy = copy)
            Field(stringResource(R.string.field_number), d.card.number, secret = true, copy = copy)
            Field(stringResource(R.string.field_expiry), d.card.expiry, copy = copy)
            Field(stringResource(R.string.field_cvv), d.card.cvv, secret = true, copy = copy)
            Field(stringResource(R.string.field_pin), d.card.pin, secret = true, copy = copy)
            Field(stringResource(R.string.field_brand), d.card.brand, copy = copy)
        }
        is ItemData.Identity -> Group { identityRows(d.identity).forEach { (label, value) -> Field(stringResource(label), value, copy = copy) } }
        is ItemData.WifiNetwork -> Group {
            Field(stringResource(R.string.field_ssid), d.ssid, copy = copy)
            Field(stringResource(R.string.field_security), stringResource(wifiLabel(d.security)))
            Field(stringResource(R.string.field_password), d.password, secret = true, copy = copy)
        }
        is ItemData.SshKey -> Group {
            Field(stringResource(R.string.field_public_key), d.publicKey, mono = true, copy = copy)
            Field(stringResource(R.string.field_fingerprint), d.fingerprint, mono = true, copy = copy)
        }
        is ItemData.Passkey -> Group {
            Field(stringResource(R.string.field_site), d.rpId, copy = copy)
            Field(stringResource(R.string.field_username), d.userName, copy = copy)
        }
        ItemData.SecureNote, ItemData.Document -> Unit
    }
}

fun identityRows(i: IdentityData): List<Pair<Int, String>> = listOf(
    R.string.field_full_name to i.fullName,
    R.string.field_email to i.email,
    R.string.field_phone to i.phone,
    R.string.field_birth_date to i.birthDate,
    R.string.field_address to listOf(listOf(i.addressLine1, i.addressNumber).filter { it.isNotEmpty() }.joinToString(", "), i.addressLine2, i.neighborhood)
        .filter { it.isNotEmpty() }.joinToString(" · "),
    R.string.field_city to listOf(i.city, i.state).filter { it.isNotEmpty() }.joinToString(" / "),
    R.string.field_postal_code to i.postalCode,
    R.string.field_country to i.country,
    R.string.field_cpf to i.cpf,
    R.string.field_rg to listOf(i.rg, i.rgIssuer, i.rgState).filter { it.isNotEmpty() }.joinToString(" "),
    R.string.field_cnh to listOf(i.cnhNumber, i.cnhCategory, i.cnhExpiry).filter { it.isNotEmpty() }.joinToString(" · "),
    R.string.field_passport to listOf(i.passportNumber, i.passportExpiry).filter { it.isNotEmpty() }.joinToString(" · "),
    R.string.field_other_document to i.otherDocument,
).filter { it.second.isNotEmpty() }

fun wifiLabel(s: WifiSecurity) = when (s) {
    WifiSecurity.OPEN -> R.string.wifi_open
    WifiSecurity.WPA_PSK -> R.string.wifi_wpa
    WifiSecurity.SAE -> R.string.wifi_sae
}

@Composable
private fun Group(content: @Composable () -> Unit) {
    Card(
        colors = CardDefaults.cardColors(containerColor = MaterialTheme.colorScheme.cardLayer),
        shape = RoundedCornerShape(24.dp),
        modifier = Modifier.fillMaxWidth(),
    ) { Column(Modifier.padding(vertical = 8.dp)) { content() } }
}

/** Um campo com rótulo; segredos ficam mascarados até "mostrar". */
@Composable
private fun Field(label: String, value: String, secret: Boolean = false, mono: Boolean = false, copy: ((String, String) -> Unit)? = null) {
    if (value.isEmpty()) return
    var shown by rememberSaveable(label) { mutableStateOf(false) }
    Row(Modifier.fillMaxWidth().heightIn(min = 56.dp).padding(start = 16.dp, end = 4.dp), verticalAlignment = Alignment.CenterVertically) {
        Column(Modifier.weight(1f).padding(vertical = 8.dp)) {
            Text(label, style = MaterialTheme.typography.labelMedium, color = MaterialTheme.colorScheme.onSurfaceVariant)
            val text = if (secret && !shown) "•".repeat(minOf(value.length, 12)) else value
            Text(text, style = MaterialTheme.typography.bodyLarge.copy(fontFamily = if (mono || (secret && shown)) FontFamily.Monospace else FontFamily.Default))
        }
        if (secret) {
            IconButton(onClick = { shown = !shown }) {
                Icon(
                    painterResource(if (shown) R.drawable.ic_visibility_off else R.drawable.ic_visibility),
                    contentDescription = stringResource(if (shown) R.string.action_hide else R.string.action_show, label.lowercase()),
                )
            }
        }
        if (copy != null) {
            IconButton(onClick = { copy(label, value) }) {
                Icon(painterResource(R.drawable.ic_content_copy), contentDescription = stringResource(R.string.action_copy, label.lowercase()))
            }
        }
    }
}

/** "Reduzir movimento": sem a barra que anda, só o número. */
@Composable
private fun reduceMotion(): Boolean {
    val cr = LocalContext.current.contentResolver
    return remember { Settings.Global.getFloat(cr, Settings.Global.ANIMATOR_DURATION_SCALE, 1f) == 0f }
}

@Composable
private fun TotpBlock(vm: ItemViewModel, copy: (String, String) -> Unit) {
    val code = vm.totp ?: return
    // A cada segundo: o código troca sozinho ao fim do período.
    LaunchedEffect(vm) {
        while (true) {
            delay(1000)
            vm.refreshTotp()
        }
    }
    val label = stringResource(R.string.field_totp)
    val still = reduceMotion()
    Group {
        Row(Modifier.fillMaxWidth().padding(start = 16.dp, end = 4.dp), verticalAlignment = Alignment.CenterVertically) {
            Column(Modifier.weight(1f).padding(vertical = 8.dp)) {
                Text(label, style = MaterialTheme.typography.labelMedium, color = MaterialTheme.colorScheme.onSurfaceVariant)
                Text(
                    code.code.chunked(3).joinToString(" "),
                    style = MaterialTheme.typography.headlineSmall.copy(fontFamily = FontFamily.Monospace),
                )
                Text(stringResource(R.string.totp_remaining, code.remainingSecs.toInt()), style = MaterialTheme.typography.bodySmall)
                if (!still) {
                    LinearProgressIndicator(
                        progress = { code.remainingSecs.toFloat() / code.periodSecs.toFloat() },
                        modifier = Modifier.widthIn(max = 160.dp).padding(top = 4.dp),
                    )
                }
            }
            IconButton(onClick = { copy(label, code.code) }) {
                Icon(painterResource(R.drawable.ic_content_copy), contentDescription = stringResource(R.string.action_copy, label.lowercase()))
            }
        }
    }
}

@Composable
private fun Banner(text: String, warn: Boolean, action: String? = null, onAction: () -> Unit = {}) {
    val x = LocalExtraColors.current
    val (bg, fg) = if (warn) x.warnContainer to x.onWarnContainer else MaterialTheme.colorScheme.surfaceContainerHigh to MaterialTheme.colorScheme.onSurface
    Column(Modifier.fillMaxWidth().clip(RoundedCornerShape(16.dp)).background(bg).padding(16.dp)) {
        Text(text, color = fg, style = MaterialTheme.typography.bodyMedium)
        if (action != null) TextButton(onClick = onAction) { Text(action) }
    }
}

@Composable
private fun Attachments(
    list: List<AttachmentInfo>,
    readOnly: Boolean,
    busy: Boolean,
    onAttach: () -> Unit,
    onOpen: (AttachmentInfo) -> Unit,
    onSave: (AttachmentInfo) -> Unit,
    onRemove: (AttachmentInfo) -> Unit,
) {
    if (list.isEmpty() && readOnly) return
    Text(stringResource(R.string.attachments), style = MaterialTheme.typography.titleSmall, modifier = Modifier.padding(top = 8.dp).semantics { heading() })
    val ctx = LocalContext.current
    list.forEach { att ->
        Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
            Icon(painterResource(R.drawable.ic_attach_file), contentDescription = null)
            Column(Modifier.weight(1f).padding(horizontal = 16.dp)) {
                Text(att.fileName, style = MaterialTheme.typography.bodyLarge)
                Text(android.text.format.Formatter.formatShortFileSize(ctx, att.size.toLong()), style = MaterialTheme.typography.bodySmall)
            }
            IconButton(onClick = { onOpen(att) }) {
                Icon(painterResource(R.drawable.ic_open_in_new), contentDescription = stringResource(R.string.attach_open, att.fileName))
            }
            IconButton(onClick = { onSave(att) }) {
                Icon(painterResource(R.drawable.ic_download), contentDescription = stringResource(R.string.attach_save, att.fileName))
            }
            if (!readOnly) {
                IconButton(onClick = { onRemove(att) }) {
                    Icon(painterResource(R.drawable.ic_close), contentDescription = stringResource(R.string.attach_remove, att.fileName))
                }
            }
        }
    }
    if (!readOnly) {
        OutlinedButton(onClick = onAttach, enabled = !busy, modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp)) {
            Icon(painterResource(R.drawable.ic_attach_file), contentDescription = null)
            Text(stringResource(R.string.attach_file), modifier = Modifier.padding(start = 8.dp))
        }
    }
    Box(Modifier.background(Color.Transparent))
}
