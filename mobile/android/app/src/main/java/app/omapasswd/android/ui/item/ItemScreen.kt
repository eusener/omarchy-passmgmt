package app.omapasswd.android.ui.item

import androidx.compose.ui.text.style.TextDecoration
import androidx.compose.ui.text.withStyle
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.Role
import androidx.compose.foundation.clickable
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.ui.graphics.Color
import app.omapasswd.android.ui.components.line
import app.omapasswd.android.ui.components.HeroShadow
import app.omapasswd.android.ui.components.SectionTitle
import app.omapasswd.android.ui.components.SecondaryButton
import app.omapasswd.android.ui.components.SmallButton
import app.omapasswd.android.ui.components.readingWidth
import app.omapasswd.android.ui.components.SecretText
import app.omapasswd.android.ui.components.LayerRow
import app.omapasswd.android.ui.components.LayerGroup
import app.omapasswd.android.ui.components.LargeItemAvatar
import app.omapasswd.android.ui.theme.card
import app.omapasswd.ffi.ItemIcon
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
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Card
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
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
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import app.omapasswd.android.AppContainer
import app.omapasswd.android.R
import app.omapasswd.android.platform.rememberFilePicker
import app.omapasswd.android.ui.components.ErrorText
import app.omapasswd.android.ui.enter.errorText
import app.omapasswd.android.ui.theme.LocalExtraColors
import app.omapasswd.android.ui.vault.LocalSnackbar
import app.omapasswd.android.ui.vault.tell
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
    val actions: @Composable () -> Unit = {
        if (item != null && !vm.readOnly) {
            val edit = stringResource(R.string.action_edit)
            if (showBack) {
                IconButton(onClick = onEdit) {
                    Icon(painterResource(R.drawable.ic_edit), contentDescription = edit, tint = MaterialTheme.colorScheme.onSurfaceVariant)
                }
            } else {
                SmallButton(edit, onEdit, Modifier.semantics { contentDescription = edit })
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
    Column(Modifier.fillMaxSize().then(if (showBack) Modifier.safeDrawingPadding() else Modifier).imePadding()) {
        // No painel do tablet, as ações ficam ao lado do título.
        if (showBack) {
            Row(Modifier.readingWidth().heightIn(min = 64.dp).padding(horizontal = 4.dp), verticalAlignment = Alignment.CenterVertically) {
                IconButton(onClick = onBack) {
                    Icon(painterResource(R.drawable.ic_arrow_back), contentDescription = stringResource(R.string.action_back))
                }
                Box(Modifier.weight(1f))
                actions()
            }
        }
        if (item == null) {
            ErrorText(vm.error?.let { errorText(it) })
            return@Column
        }
        Column(
            Modifier.fillMaxSize().verticalScroll(rememberScrollState()).padding(horizontal = if (showBack) 16.dp else 32.dp)
                .padding(top = if (showBack) 0.dp else 24.dp, bottom = 32.dp).readingWidth(),
            verticalArrangement = Arrangement.spacedBy(16.dp),
        ) {
            Title(item, vm.icon(item)) { if (!showBack) actions() }
            val totp = vm.totp
            Fields(vm, item, copy)
            LayerGroup(inset = 16.dp) {
                (item.data as? ItemData.Login)?.urls?.filter { it.url.isNotEmpty() }?.forEach {
                    row { Field(stringResource(R.string.field_website), it.url, link = true, copy = copy) }
                }
                if (item.notes.isNotEmpty()) row { Field(stringResource(R.string.field_notes), item.notes, copy = copy) }
            }
            LayerGroup(inset = 16.dp) {
                item.fields.filter { it.value.isNotEmpty() }.forEach { f ->
                    row { Field(f.label, f.value, secret = f.kind == FieldKind.HIDDEN, copy = copy) }
                }
            }
            if (vm.readOnly) Banner(stringResource(R.string.item_read_only), warn = false)
            if (totp?.clockWarning == true) Banner(stringResource(R.string.totp_clock))
            val see = stringResource(R.string.warn_open_security)
            when {
                vm.warnings.breaches > 0 -> Banner(stringResource(R.string.warn_breached, vm.warnings.breaches.toInt()), action = see, onAction = onOpenSecurity)
                vm.warnings.reusedIn > 1 -> Banner(stringResource(R.string.warn_reused, vm.warnings.reusedIn), action = see, onAction = onOpenSecurity)
                vm.warnings.weak -> Banner(stringResource(R.string.warn_weak), action = see, onAction = onOpenSecurity)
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
private fun Title(item: ItemRecord, icon: ItemIcon, actions: @Composable () -> Unit) {
    val kind = kindOf(item.data)
    Row(verticalAlignment = Alignment.CenterVertically, modifier = Modifier.padding(vertical = 8.dp)) {
        LargeItemAvatar(icon)
        Column(Modifier.weight(1f).padding(start = 16.dp), verticalArrangement = Arrangement.spacedBy(4.dp)) {
            Text(item.title, style = MaterialTheme.typography.headlineLarge, modifier = Modifier.semantics { heading() })
            val pending = if (item.pending) " · " + stringResource(R.string.item_pending) else ""
            Text(stringResource(kindLabel(kind)) + pending, style = MaterialTheme.typography.bodyMedium, color = MaterialTheme.colorScheme.onSurfaceVariant)
        }
        actions()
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

/** Os campos do tipo do item, no cartão de destaque; o código 2FA fecha o do login. */
@Composable
private fun Fields(vm: ItemViewModel, item: ItemRecord, copy: (String, String) -> Unit) {
    LayerGroup(elevation = HeroShadow, inset = 16.dp) {
        fun field(label: Int, value: String, secret: Boolean = false, mono: Boolean = false) {
            if (value.isNotEmpty()) row { Field(stringResource(label), value, secret, mono, copy = copy) }
        }
        when (val d = item.data) {
            is ItemData.Login -> {
                field(R.string.field_username, d.username)
                field(R.string.field_password, d.password, secret = true)
                if (vm.totp != null) row { TotpRow(vm, copy) }
            }
            is ItemData.Card -> {
                field(R.string.field_holder, d.card.holder)
                field(R.string.field_number, d.card.number, secret = true)
                field(R.string.field_expiry, d.card.expiry)
                field(R.string.field_cvv, d.card.cvv, secret = true)
                field(R.string.field_pin, d.card.pin, secret = true)
                field(R.string.field_brand, d.card.brand)
            }
            is ItemData.Identity -> identityRows(d.identity).forEach { (label, value) -> field(label, value) }
            is ItemData.WifiNetwork -> {
                field(R.string.field_ssid, d.ssid)
                row { Field(stringResource(R.string.field_security), stringResource(wifiLabel(d.security))) }
                field(R.string.field_password, d.password, secret = true)
            }
            is ItemData.SshKey -> {
                field(R.string.field_public_key, d.publicKey, mono = true)
                field(R.string.field_fingerprint, d.fingerprint, mono = true)
            }
            is ItemData.Passkey -> {
                field(R.string.field_site, d.rpId)
                field(R.string.field_username, d.userName)
            }
            ItemData.SecureNote, ItemData.Document -> Unit
        }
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

/** Um campo com rótulo; segredos ficam mascarados até "mostrar". */
@Composable
private fun Field(label: String, value: String, secret: Boolean = false, mono: Boolean = false, link: Boolean = false, copy: ((String, String) -> Unit)? = null) {
    var shown by rememberSaveable(label) { mutableStateOf(false) }
    Row(Modifier.fillMaxWidth().heightIn(min = 80.dp).padding(start = 16.dp, end = 4.dp), verticalAlignment = Alignment.CenterVertically) {
        Column(Modifier.weight(1f).padding(vertical = 12.dp), verticalArrangement = Arrangement.spacedBy(4.dp)) {
            Text(label, style = MaterialTheme.typography.labelMedium, color = MaterialTheme.colorScheme.onSurfaceVariant)
            val text = if (secret && !shown) "•".repeat(minOf(value.length, 12)) else value
            if (mono || secret) {
                SecretText(text)
            } else {
                Text(text, style = MaterialTheme.typography.bodyLarge, color = if (link) MaterialTheme.colorScheme.primary else Color.Unspecified)
            }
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

/** "Reduzir movimento": o anel fica parado, só o número muda. */
@Composable
private fun reduceMotion(): Boolean {
    val cr = LocalContext.current.contentResolver
    return remember { Settings.Global.getFloat(cr, Settings.Global.ANIMATOR_DURATION_SCALE, 1f) == 0f }
}

@Composable
private fun TotpRow(vm: ItemViewModel, copy: (String, String) -> Unit) {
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
    val secs = code.remainingSecs.toInt()
    Row(Modifier.fillMaxWidth().heightIn(min = 80.dp).padding(start = 16.dp, end = 4.dp), verticalAlignment = Alignment.CenterVertically) {
        Column(Modifier.weight(1f).padding(vertical = 12.dp), verticalArrangement = Arrangement.spacedBy(4.dp)) {
            Text(label, style = MaterialTheme.typography.labelMedium, color = MaterialTheme.colorScheme.onSurfaceVariant)
            SecretText(code.code.chunked(3).joinToString(" "), style = MaterialTheme.typography.headlineSmall)
        }
        val left = stringResource(R.string.totp_remaining, secs)
        Box(Modifier.clearAndSetSemantics { contentDescription = left }, contentAlignment = Alignment.Center) {
            CircularProgressIndicator(
                progress = { if (still) 1f else secs.toFloat() / code.periodSecs.toFloat() },
                modifier = Modifier.size(40.dp),
                color = if (secs <= 5) MaterialTheme.colorScheme.error else MaterialTheme.colorScheme.primary,
                strokeWidth = 3.dp, // fora da grade: a espessura do anel no mockup
                trackColor = MaterialTheme.colorScheme.line,
                gapSize = 0.dp,
            )
            Text("$secs", style = MaterialTheme.typography.bodySmall, color = MaterialTheme.colorScheme.onSurfaceVariant)
        }
        IconButton(onClick = { copy(label, code.code) }) {
            Icon(
                painterResource(R.drawable.ic_content_copy),
                contentDescription = stringResource(R.string.action_copy, label.lowercase()),
                tint = MaterialTheme.colorScheme.onSurfaceVariant,
            )
        }
    }
}

/** Um aviso sobre o item. Com [action], ele todo é o botão. */
@Composable
private fun Banner(text: String, warn: Boolean = true, action: String? = null, onAction: () -> Unit = {}) {
    val x = LocalExtraColors.current
    val scheme = MaterialTheme.colorScheme
    val (bg, fg) = if (warn) x.warnContainer to x.onWarnContainer else scheme.secondaryContainer to scheme.onSecondaryContainer
    Row(
        Modifier.fillMaxWidth().clip(MaterialTheme.shapes.card).background(bg)
            .then(if (action != null) Modifier.clickable(role = Role.Button, onClick = onAction) else Modifier)
            .heightIn(min = 48.dp).padding(horizontal = 16.dp, vertical = 12.dp),
        horizontalArrangement = Arrangement.spacedBy(16.dp),
    ) {
        Icon(painterResource(if (warn) R.drawable.ic_warning else R.drawable.ic_visibility), contentDescription = null, tint = fg)
        Text(
            buildAnnotatedString {
                append(text)
                if (action != null) {
                    append(" ")
                    withStyle(SpanStyle(textDecoration = TextDecoration.Underline)) { append(action) }
                }
            },
            color = fg,
            style = MaterialTheme.typography.bodyMedium,
        )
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
    SectionTitle(stringResource(R.string.attachments))
    val ctx = LocalContext.current
    LayerGroup {
        list.forEach { att ->
            row {
                LayerRow(
                    att.fileName,
                    sub = android.text.format.Formatter.formatShortFileSize(ctx, att.size.toLong()),
                    leading = { Icon(painterResource(R.drawable.ic_attach_file), contentDescription = null) },
                    actions = {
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
                    },
                )
            }
        }
    }
    if (!readOnly) {
        SecondaryButton(stringResource(R.string.attach_file), onAttach, enabled = !busy, icon = R.drawable.ic_attach_file)
    }
}
