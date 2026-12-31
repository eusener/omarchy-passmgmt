package app.omapasswd.android.ui.enter

import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.foundation.layout.Spacer
import app.omapasswd.android.ui.components.PlainButton
import app.omapasswd.android.ui.components.SecondaryButton
import app.omapasswd.android.ui.components.SealBadge
import app.omapasswd.android.ui.components.EntryPage
import app.omapasswd.android.ui.components.SecretText
import app.omapasswd.android.ui.components.LayerRow
import app.omapasswd.android.ui.components.LayerGroup
import app.omapasswd.android.ui.components.LayerCard
import androidx.activity.compose.BackHandler
import androidx.activity.compose.LocalActivity
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.text.selection.SelectionContainer
import androidx.compose.material3.FilledTonalButton
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Switch
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.key
import androidx.compose.ui.Modifier
import androidx.compose.ui.autofill.ContentType
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.foundation.selection.toggleable
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.unit.dp
import app.omapasswd.android.R
import app.omapasswd.android.platform.BiometricAvailability
import app.omapasswd.android.ui.components.ErrorText
import app.omapasswd.android.ui.components.PasswordInput
import app.omapasswd.android.ui.components.PrimaryButton
import app.omapasswd.android.ui.components.EntryStep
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
        Step.ScanPair -> EntryStep(stringResource(R.string.qr_pair_title), onBack = vm::back) {
            key(vm.scanAttempt) {
                QrScanner(setOf(QrKind.Pairing), stringResource(R.string.qr_pair_hint), vm::pairScanned)
            }
            ErrorText(error)
        }
        is Step.ConfirmPair -> EntryStep(
            stringResource(R.string.pair_confirm_title),
            onBack = vm::back,
            body = stringResource(R.string.pair_confirm_body),
        ) {
            Facts(listOf(R.string.label_account to step.offer.email, R.string.label_server to step.offer.serverUrl))
            PrimaryButton(stringResource(R.string.pair_confirm_yes), { vm.confirmPair(true) })
            SecondaryButton(stringResource(R.string.pair_confirm_no), { vm.confirmPair(false) })
        }
        Step.KitForm -> EntryStep(stringResource(R.string.kit_title), onBack = vm::back) {
            FilledTonalButton(onClick = vm::scanKit, modifier = Modifier.fillMaxWidth().heightIn(min = 56.dp)) {
                Icon(painterResource(R.drawable.ic_qr_code_scanner), contentDescription = null)
                Text(stringResource(R.string.kit_scan), modifier = Modifier.padding(start = 8.dp))
            }
            TextInput(vm.server, { vm.server = it }, stringResource(R.string.field_server), keyboardType = KeyboardType.Uri)
            TextInput(vm.email, { vm.email = it }, stringResource(R.string.field_email), keyboardType = KeyboardType.Email, contentType = ContentType.EmailAddress)
            TextInput(vm.secretKey, { vm.secretKey = it }, stringResource(R.string.field_secret_key), keyboardType = KeyboardType.Password, secret = true)
            ErrorText(error)
            PrimaryButton(
                stringResource(R.string.action_continue),
                vm::formDone,
                busy = vm.busy,
                enabled = vm.server.isNotBlank() && vm.email.isNotBlank() && vm.secretKey.isNotBlank(),
            )
        }
        Step.ScanKit -> EntryStep(stringResource(R.string.kit_scan), onBack = vm::back) {
            key(vm.scanAttempt) {
                QrScanner(setOf(QrKind.Kit), stringResource(R.string.qr_kit_hint), vm::kitScanned)
            }
            ErrorText(error)
        }
        Step.InviteForm -> EntryStep(stringResource(R.string.invite_title), onBack = vm::back) {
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
        is Step.Fingerprint -> EntryStep(
            stringResource(R.string.fingerprint_title),
            onBack = vm::back,
            body = stringResource(R.string.fingerprint_body),
        ) {
            Facts(listOf(R.string.label_server to vm.server), mono = step.fingerprint)
            PrimaryButton(stringResource(R.string.fingerprint_match), { vm.fingerprintChecked(true) })
            SecondaryButton(stringResource(R.string.fingerprint_mismatch), { vm.fingerprintChecked(false) })
        }
        Step.Password -> EntryStep(stringResource(R.string.password_title), onBack = vm::back) {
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
        is Step.ReplaceOther -> EntryStep(
            stringResource(R.string.replace_title),
            onBack = null,
            body = step.currentEmail?.let { stringResource(R.string.replace_body, it) } ?: stringResource(R.string.replace_body_unknown),
        ) {
            ErrorText(error)
            PrimaryButton(stringResource(R.string.replace_yes), { vm.replace(true, activity) }, busy = vm.busy)
            SecondaryButton(stringResource(R.string.action_cancel), { vm.replace(false, activity) })
        }
        is Step.SaveKit -> EntryStep(stringResource(R.string.newkit_title), onBack = null, body = stringResource(R.string.newkit_body)) {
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
    EntryPage {
        SealBadge(Modifier.padding(top = 48.dp)) {
            Icon(painterResource(R.drawable.ic_lock), contentDescription = null, modifier = Modifier.size(40.dp))
        }
        Text(stringResource(R.string.app_name), style = MaterialTheme.typography.displaySmall, modifier = Modifier.padding(top = 8.dp).semantics { heading() })
        Text(stringResource(R.string.welcome_body), style = MaterialTheme.typography.bodyLarge, color = MaterialTheme.colorScheme.onSurfaceVariant)
        Spacer(Modifier.weight(1f))
        ErrorText(error)
        PrimaryButton(stringResource(R.string.enter_with_qr), { vm.start(Method.Pair) }, icon = R.drawable.ic_qr_code_scanner)
        SecondaryButton(stringResource(R.string.enter_with_kit), { vm.start(Method.Kit) })
        PlainButton(stringResource(R.string.enter_with_invite), { vm.start(Method.Invite) })
    }
}

/** Rótulo e valor, com um valor longo em fonte mono (impressão digital, Secret Key). */
@Composable
private fun Facts(rows: List<Pair<Int, String>>, mono: String? = null, monoLabel: Int? = null) {
    LayerCard {
        Column(verticalArrangement = Arrangement.spacedBy(16.dp)) {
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
                        SecretText(mono)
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
    LayerGroup {
        row {
            LayerRow(
                stringResource(R.string.biometric_toggle),
                Modifier.toggleable(value = checked && enabled, enabled = enabled, role = Role.Switch, onValueChange = onChange),
                sub = reason,
                leading = { Icon(painterResource(R.drawable.ic_fingerprint), contentDescription = null) },
                trailing = { Switch(checked = checked && enabled, onCheckedChange = null, enabled = enabled) },
            )
        }
    }
}

@Composable
fun errorText(e: UiError): String = when (e) {
    is UiError.Text -> stringResource(e.id)
    is UiError.Thrown -> e.error.userMessage(LocalContext.current.resources)
}
