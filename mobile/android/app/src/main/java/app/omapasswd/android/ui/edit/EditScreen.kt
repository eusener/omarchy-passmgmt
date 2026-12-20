package app.omapasswd.android.ui.edit

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawingPadding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.selection.toggleable
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Button
import androidx.compose.material3.FilterChip
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Switch
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.unit.dp
import app.omapasswd.android.R
import app.omapasswd.android.ui.components.ErrorText
import app.omapasswd.android.ui.components.PasswordInput
import app.omapasswd.android.ui.components.TextInput
import app.omapasswd.android.ui.enter.errorText
import app.omapasswd.android.ui.item.wifiLabel
import app.omapasswd.android.ui.vault.kindLabel
import app.omapasswd.ffi.IdentityData
import app.omapasswd.ffi.ItemKind
import app.omapasswd.ffi.WifiSecurity

/** Criar e editar, como no mockup Edit. */
@Composable
fun EditScreen(vm: EditViewModel, onClose: () -> Unit) {
    val kindName = stringResource(kindLabel(vm.kind))
    Column(Modifier.fillMaxSize().safeDrawingPadding().imePadding()) {
        Row(Modifier.fillMaxWidth().padding(4.dp), verticalAlignment = Alignment.CenterVertically) {
            IconButton(onClick = onClose) {
                Icon(painterResource(R.drawable.ic_close), contentDescription = stringResource(R.string.action_cancel))
            }
            Text(
                if (vm.isNew) stringResource(R.string.edit_new_title, kindName.lowercase()) else stringResource(R.string.edit_title, vm.title),
                style = MaterialTheme.typography.titleLarge,
                modifier = Modifier.weight(1f).semantics { heading() },
                maxLines = 1,
            )
            Button(onClick = vm::save, enabled = vm.loaded && !vm.busy && vm.vaultId != null, modifier = Modifier.padding(end = 8.dp)) {
                Text(stringResource(R.string.action_save))
            }
        }
        if (!vm.loaded) {
            ErrorText(vm.error?.let { errorText(it) })
            return@Column
        }
        Column(
            Modifier.fillMaxSize().verticalScroll(rememberScrollState()).padding(horizontal = 16.dp).padding(bottom = 32.dp),
            verticalArrangement = Arrangement.spacedBy(12.dp),
        ) {
            ErrorText(vm.error?.let { errorText(it) })
            if (vm.isNew && vm.vaults.size > 1) VaultChooser(vm)
            TextInput(vm.title, { vm.title = it }, stringResource(R.string.field_title))
            when (vm.kind) {
                ItemKind.LOGIN -> {
                    TextInput(vm.username, { vm.username = it }, stringResource(R.string.field_username), keyboardType = KeyboardType.Email)
                    PasswordWithGenerator(vm)
                    TextInput(vm.website, { vm.website = it }, stringResource(R.string.field_website), keyboardType = KeyboardType.Uri)
                    TextInput(vm.totp, { vm.totp = it }, stringResource(R.string.field_totp_secret))
                }
                ItemKind.CARD -> CardFields(vm)
                ItemKind.IDENTITY -> IdentityFields(vm)
                ItemKind.WIFI_NETWORK -> {
                    TextInput(vm.ssid, { vm.ssid = it }, stringResource(R.string.field_ssid))
                    Text(stringResource(R.string.field_security), style = MaterialTheme.typography.labelLarge)
                    FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                        WifiSecurity.entries.forEach { s ->
                            FilterChip(selected = vm.wifiSecurity == s, onClick = { vm.wifiSecurity = s }, label = { Text(stringResource(wifiLabel(s))) })
                        }
                    }
                    if (vm.wifiSecurity != WifiSecurity.OPEN) PasswordWithGenerator(vm)
                    Row(
                        Modifier.fillMaxWidth().heightIn(min = 48.dp).toggleable(vm.wifiHidden, role = Role.Switch) { vm.wifiHidden = it },
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        Text(stringResource(R.string.field_hidden_network), Modifier.weight(1f))
                        Switch(checked = vm.wifiHidden, onCheckedChange = null)
                    }
                }
                ItemKind.SSH_KEY -> if (vm.isNew) SshFields(vm)
                else -> Unit
            }
            OutlinedTextField(
                value = vm.notes,
                onValueChange = { vm.notes = it },
                label = { Text(stringResource(R.string.field_notes)) },
                minLines = if (vm.kind == ItemKind.SECURE_NOTE) 6 else 3,
                modifier = Modifier.fillMaxWidth(),
            )
        }
    }
}

@Composable
private fun VaultChooser(vm: EditViewModel) {
    Text(stringResource(R.string.field_vault), style = MaterialTheme.typography.labelLarge)
    FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
        vm.vaults.forEach { v ->
            FilterChip(selected = vm.vaultId == v.vaultId, onClick = { vm.vaultId = v.vaultId }, label = { Text(v.name) })
        }
    }
}

@Composable
private fun PasswordWithGenerator(vm: EditViewModel) {
    PasswordInput(vm.password, { vm.password = it }, stringResource(R.string.field_password))
    if (vm.password.isNotEmpty()) {
        val s = vm.strength()
        val names = listOf(R.string.strength_0, R.string.strength_1, R.string.strength_2, R.string.strength_3, R.string.strength_4)
        Column {
            LinearProgressIndicator(progress = { (s + 1) / 5f }, modifier = Modifier.fillMaxWidth())
            Text(stringResource(R.string.strength_label, stringResource(names[s.coerceIn(0, 4)])), style = MaterialTheme.typography.bodySmall)
        }
    }
    OutlinedButton(onClick = vm::generate) {
        Icon(painterResource(R.drawable.ic_password), contentDescription = null)
        Text(stringResource(R.string.generate_password), modifier = Modifier.padding(start = 8.dp))
    }
}

@Composable
private fun CardFields(vm: EditViewModel) {
    val c = vm.card
    TextInput(c.holder, { vm.card = c.copy(holder = it) }, stringResource(R.string.field_holder))
    TextInput(c.number, { vm.card = c.copy(number = it) }, stringResource(R.string.field_number), keyboardType = KeyboardType.Number)
    TextInput(c.expiry, { vm.card = c.copy(expiry = it) }, stringResource(R.string.field_expiry))
    PasswordInput(c.cvv, { vm.card = c.copy(cvv = it) }, stringResource(R.string.field_cvv))
    PasswordInput(c.pin, { vm.card = c.copy(pin = it) }, stringResource(R.string.field_pin))
    TextInput(c.brand, { vm.card = c.copy(brand = it) }, stringResource(R.string.field_brand))
}

@Composable
private fun IdentityFields(vm: EditViewModel) {
    val i = vm.identity
    val set = { f: (IdentityData) -> IdentityData -> vm.identity = f(vm.identity) }
    TextInput(i.fullName, { v -> set { it.copy(fullName = v) } }, stringResource(R.string.field_full_name))
    TextInput(i.email, { v -> set { it.copy(email = v) } }, stringResource(R.string.field_email), keyboardType = KeyboardType.Email)
    TextInput(i.phone, { v -> set { it.copy(phone = v) } }, stringResource(R.string.field_phone), keyboardType = KeyboardType.Phone)
    TextInput(i.birthDate, { v -> set { it.copy(birthDate = v) } }, stringResource(R.string.field_birth_date))
    TextInput(i.cpf, { v -> set { it.copy(cpf = v) } }, stringResource(R.string.field_cpf), keyboardType = KeyboardType.Number)
    TextInput(i.rg, { v -> set { it.copy(rg = v) } }, stringResource(R.string.field_rg))
    TextInput(i.addressLine1, { v -> set { it.copy(addressLine1 = v) } }, stringResource(R.string.field_address))
    TextInput(i.city, { v -> set { it.copy(city = v) } }, stringResource(R.string.field_city))
    TextInput(i.state, { v -> set { it.copy(state = v) } }, stringResource(R.string.field_state))
    TextInput(i.postalCode, { v -> set { it.copy(postalCode = v) } }, stringResource(R.string.field_postal_code))
    TextInput(i.country, { v -> set { it.copy(country = v) } }, stringResource(R.string.field_country))
    TextInput(i.passportNumber, { v -> set { it.copy(passportNumber = v) } }, stringResource(R.string.field_passport))
}

@Composable
private fun SshFields(vm: EditViewModel) {
    FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
        FilterChip(selected = vm.sshMode == SshMode.Generate, onClick = { vm.sshMode = SshMode.Generate }, label = { Text(stringResource(R.string.ssh_generate)) })
        FilterChip(selected = vm.sshMode == SshMode.Import, onClick = { vm.sshMode = SshMode.Import }, label = { Text(stringResource(R.string.ssh_import)) })
    }
    when (vm.sshMode) {
        SshMode.Generate -> TextInput(vm.sshComment, { vm.sshComment = it }, stringResource(R.string.field_comment))
        SshMode.Import -> {
            OutlinedTextField(
                value = vm.sshPrivate,
                onValueChange = { vm.sshPrivate = it },
                label = { Text(stringResource(R.string.field_private_key)) },
                minLines = 4,
                textStyle = MaterialTheme.typography.bodySmall.copy(fontFamily = FontFamily.Monospace),
                modifier = Modifier.fillMaxWidth(),
            )
            if (vm.needsPassphrase) PasswordInput(vm.sshPassphrase, { vm.sshPassphrase = it }, stringResource(R.string.field_passphrase))
        }
    }
    Box(Modifier)
}
