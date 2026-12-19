package app.omapasswd.android.ui.enter

import androidx.activity.compose.BackHandler
import androidx.activity.compose.LocalActivity
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.text.selection.SelectionContainer
import androidx.compose.material3.Card
import androidx.compose.material3.CardDefaults
import androidx.compose.material3.FilledTonalButton
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Switch
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.key
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.autofill.ContentType
import androidx.compose.ui.draw.clip
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.foundation.selection.toggleable
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.unit.dp
import app.omapasswd.android.R
import app.omapasswd.android.platform.BiometricAvailability
import app.omapasswd.android.ui.components.ErrorText
import app.omapasswd.android.ui.components.PasswordInput
import app.omapasswd.android.ui.components.PrimaryButton
import app.omapasswd.android.ui.components.StepScreen
import app.omapasswd.android.ui.components.TextInput
import app.omapasswd.android.ui.qr.QrKind
import app.omapasswd.android.ui.qr.QrScanner
import app.omapasswd.android.ui.userMessage

/** A entrada no aparelho, passo a passo, como no mockup Onboarding. */
@Composable
fun EnterFlow(vm: EnterViewModel) {
    BackHandler(enabled = vm.step != Step.Welcome && !vm.busy) { vm.back() }
    val activity = LocalActivity.current
    val error = vm.error?.let { errorText(it) }
    when (val step = vm.step) {
        Step.Welcome -> Welcome(vm, error)
        Step.ScanPair -> StepScreen(stringResource(R.string.qr_pair_title), onBack = vm::back) {
            key(vm.scanAttempt) {
                QrScanner(setOf(QrKind.Pairing), stringResource(R.string.qr_pair_hint), vm::pairScanned)
            }
            ErrorText(error)
        }
        is Step.ConfirmPair -> StepScreen(
            stringResource(R.string.pair_confirm_title),
            onBack = vm::back,
            body = stringResource(R.string.pair_confirm_body),
        ) {
            Facts(listOf(R.string.label_account to step.offer.email, R.string.label_server to step.offer.serverUrl))
            PrimaryButton(stringResource(R.string.pair_confirm_yes), { vm.confirmPair(true) })
            OutlinedButton(onClick = { vm.confirmPair(false) }, modifier = Modifier.fillMaxWidth().heightIn(min = 56.dp)) {
                Text(stringResource(R.string.pair_confirm_no))
            }
        }
        Step.KitForm -> StepScreen(stringResource(R.string.kit_title), onBack = vm::back) {
            FilledTonalButton(onClick = vm::scanKit, modifier = Modifier.fillMaxWidth().heightIn(min = 56.dp)) {
                Icon(painterResource(R.drawable.ic_qr_code_scanner), contentDescription = null)
                Text(stringResource(R.string.kit_scan), modifier = Modifier.padding(start = 8.dp))
            }
            TextInput(vm.server, { vm.server = it }, stringResource(R.string.field_server), keyboardType = KeyboardType.Uri)
            TextInput(vm.email, { vm.email = it }, stringResource(R.string.field_email), keyboardType = KeyboardType.Email, contentType = ContentType.EmailAddress)
            TextInput(vm.secretKey, { vm.secretKey = it }, stringResource(R.string.field_secret_key), keyboardType = KeyboardType.Password)
            ErrorText(error)
            PrimaryButton(
                stringResource(R.string.action_continue),
                vm::formDone,
                busy = vm.busy,
                enabled = vm.server.isNotBlank() && vm.email.isNotBlank() && vm.secretKey.isNotBlank(),
            )
        }
        Step.ScanKit -> StepScreen(stringResource(R.string.kit_scan), onBack = vm::back) {
            key(vm.scanAttempt) {
                QrScanner(setOf(QrKind.Kit), stringResource(R.string.qr_kit_hint), vm::kitScanned)
            }
            ErrorText(error)
        }
        Step.InviteForm -> StepScreen(stringResource(R.string.invite_title), onBack = vm::back) {
            TextInput(vm.server, { vm.server = it }, stringResource(R.string.field_server), keyboardType = KeyboardType.Uri)
            TextInput(vm.invite, { vm.invite = it }, stringResource(R.string.field_invite))
            TextInput(vm.email, { vm.email = it }, stringResource(R.string.field_email), keyboardType = KeyboardType.Email, contentType = ContentType.EmailAddress)
            ErrorText(error)
            PrimaryButton(
                stringResource(R.string.action_continue),
                vm::formDone,
                busy = vm.busy,
                enabled = vm.server.isNotBlank() && vm.invite.isNotBlank() && vm.email.isNotBlank(),
            )
        }
        is Step.Fingerprint -> StepScreen(
            stringResource(R.string.fingerprint_title),
            onBack = vm::back,
            body = stringResource(R.string.fingerprint_body),
        ) {
            Facts(listOf(R.string.label_server to vm.server), mono = step.fingerprint)
            PrimaryButton(stringResource(R.string.fingerprint_match), { vm.fingerprintChecked(true) })
            OutlinedButton(onClick = { vm.fingerprintChecked(false) }, modifier = Modifier.fillMaxWidth().heightIn(min = 56.dp)) {
                Text(stringResource(R.string.fingerprint_mismatch))
            }
        }
        Step.Password -> StepScreen(stringResource(R.string.password_title), onBack = vm::back) {
            val submit = { vm.submit(activity) }
            if (vm.method == Method.Invite) {
                PasswordInput(vm.password, { vm.password = it }, stringResource(R.string.password_new))
                PasswordInput(vm.repeat, { vm.repeat = it }, stringResource(R.string.password_repeat), onDone = submit)
            } else {
                PasswordInput(vm.password, { vm.password = it }, stringResource(R.string.password_field), onDone = submit)
            }
            BiometricToggle(vm.biometric, { vm.biometric = it }, vm.biometricAvailability)
            ErrorText(error)
            PrimaryButton(
                stringResource(if (vm.method == Method.Invite) R.string.register_action else R.string.enter_action),
                submit,
                busy = vm.busy,
                enabled = vm.password.isNotEmpty(),
            )
        }
        is Step.ReplaceOther -> StepScreen(
            stringResource(R.string.replace_title),
            onBack = null,
            body = step.currentEmail?.let { stringResource(R.string.replace_body, it) } ?: stringResource(R.string.replace_body_unknown),
        ) {
            ErrorText(error)
            PrimaryButton(stringResource(R.string.replace_yes), { vm.replace(true, activity) }, busy = vm.busy)
            OutlinedButton(onClick = { vm.replace(false, activity) }, modifier = Modifier.fillMaxWidth().heightIn(min = 56.dp)) {
                Text(stringResource(R.string.action_cancel))
            }
        }
        is Step.SaveKit -> StepScreen(stringResource(R.string.newkit_title), onBack = null, body = stringResource(R.string.newkit_body)) {
            Facts(
                listOf(R.string.label_account to step.kit.email, R.string.label_server to step.kit.serverUrl),
                mono = step.kit.secretKey,
                monoLabel = R.string.field_secret_key,
            )
            PrimaryButton(stringResource(R.string.newkit_done), vm::kitSaved)
        }
    }
}

@Composable
private fun Welcome(vm: EnterViewModel, error: String?) {
    StepScreen(stringResource(R.string.app_name), onBack = null, body = stringResource(R.string.welcome_body)) {
        Box(
            Modifier.padding(vertical = 16.dp).size(96.dp).clip(CircleShape).background(MaterialTheme.colorScheme.primaryContainer).align(Alignment.CenterHorizontally),
            contentAlignment = Alignment.Center,
        ) {
            Icon(painterResource(R.drawable.ic_lock), contentDescription = null, tint = MaterialTheme.colorScheme.onPrimaryContainer, modifier = Modifier.size(40.dp))
        }
        ErrorText(error)
        PrimaryButton(stringResource(R.string.enter_with_qr), { vm.start(Method.Pair) })
        FilledTonalButton(onClick = { vm.start(Method.Kit) }, modifier = Modifier.fillMaxWidth().heightIn(min = 56.dp)) {
            Text(stringResource(R.string.enter_with_kit))
        }
        OutlinedButton(onClick = { vm.start(Method.Invite) }, modifier = Modifier.fillMaxWidth().heightIn(min = 56.dp)) {
            Text(stringResource(R.string.enter_with_invite))
        }
    }
}

/** Rótulo e valor, com um valor longo em fonte mono (impressão digital, Secret Key). */
@Composable
private fun Facts(rows: List<Pair<Int, String>>, mono: String? = null, monoLabel: Int? = null) {
    Card(colors = CardDefaults.cardColors(containerColor = MaterialTheme.colorScheme.surfaceContainerHigh), modifier = Modifier.fillMaxWidth()) {
        Column(Modifier.padding(16.dp), verticalArrangement = Arrangement.spacedBy(12.dp)) {
            rows.forEach { (label, value) ->
                Column {
                    Text(stringResource(label), style = MaterialTheme.typography.labelMedium, color = MaterialTheme.colorScheme.onSurfaceVariant)
                    Text(value, style = MaterialTheme.typography.bodyLarge)
                }
            }
            if (mono != null) {
                Column {
                    if (monoLabel != null) {
                        Text(stringResource(monoLabel), style = MaterialTheme.typography.labelMedium, color = MaterialTheme.colorScheme.onSurfaceVariant)
                    }
                    SelectionContainer {
                        Text(mono, style = MaterialTheme.typography.bodyLarge.copy(fontFamily = FontFamily.Monospace))
                    }
                }
            }
        }
    }
}

@Composable
private fun BiometricToggle(checked: Boolean, onChange: (Boolean) -> Unit, availability: BiometricAvailability) {
    val enabled = availability == BiometricAvailability.Available
    val reason = when (availability) {
        BiometricAvailability.Available -> null
        BiometricAvailability.NoneEnrolled -> stringResource(R.string.biometric_none_enrolled)
        BiometricAvailability.NoStrongBiometric -> stringResource(R.string.biometric_unavailable)
    }
    Row(
        Modifier.fillMaxWidth().heightIn(min = 56.dp)
            .toggleable(value = checked && enabled, enabled = enabled, role = Role.Switch, onValueChange = onChange),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Icon(painterResource(R.drawable.ic_fingerprint), contentDescription = null, modifier = Modifier.padding(end = 16.dp))
        Column(Modifier.weight(1f)) {
            Text(stringResource(R.string.biometric_toggle), style = MaterialTheme.typography.bodyLarge)
            if (reason != null) Text(reason, style = MaterialTheme.typography.bodyMedium, color = MaterialTheme.colorScheme.onSurfaceVariant)
        }
        Switch(checked = checked && enabled, onCheckedChange = null, enabled = enabled)
    }
}

@Composable
fun errorText(e: UiError): String = when (e) {
    is UiError.Text -> stringResource(e.id)
    is UiError.Thrown -> e.error.userMessage(LocalContext.current.resources)
}
