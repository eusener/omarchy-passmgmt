package app.omapasswd.android.ui.settings

import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.selection.toggleable
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Checkbox
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.unit.dp
import androidx.lifecycle.ViewModel
import androidx.lifecycle.viewModelScope
import app.omapasswd.android.AppContainer
import app.omapasswd.android.R
import app.omapasswd.android.ui.components.ErrorText
import app.omapasswd.android.ui.components.PasswordInput
import app.omapasswd.android.ui.components.PrimaryButton
import app.omapasswd.android.ui.components.StepScreen
import app.omapasswd.android.ui.enter.UiError
import app.omapasswd.android.ui.enter.errorText
import app.omapasswd.android.ui.share.Alert
import app.omapasswd.android.ui.share.Note
import app.omapasswd.android.ui.vault.dateOf
import app.omapasswd.android.ui.vault.rememberCopy
import app.omapasswd.android.ui.vault.whenOf
import app.omapasswd.ffi.DeviceInfo
import app.omapasswd.ffi.EmergencyKit
import app.omapasswd.ffi.IntegrityInfo
import app.omapasswd.ffi.QrMatrix
import kotlinx.coroutines.launch

// ---------------------------------------------------------------- dispositivos

class DevicesViewModel(private val container: AppContainer) : ViewModel() {
    var devices by mutableStateOf<List<DeviceInfo>?>(null)
        private set

    /** Revogados nesta visita: a lista do servidor já não os traz. */
    var revoked by mutableStateOf(emptyList<DeviceInfo>())
        private set
    var confirming by mutableStateOf<DeviceInfo?>(null)
        private set
    var lost by mutableStateOf(false)
    var lostNote by mutableStateOf(false)
        private set
    var error by mutableStateOf<UiError?>(null)
        private set

    init {
        viewModelScope.launch { reload() }
    }

    private suspend fun reload() {
        devices = runCatching { container.client.devices() }.getOrDefault(emptyList())
    }

    fun ask(d: DeviceInfo) {
        confirming = d
        lost = false
        error = null
    }

    fun cancel() {
        confirming = null
    }

    fun revoke() {
        val d = confirming ?: return
        viewModelScope.launch {
            try {
                lostNote = container.client.revokeDevice(d.deviceId, lost)
                revoked = revoked + d
                confirming = null
                reload()
            } catch (e: Exception) {
                error = UiError.Thrown(e)
            }
        }
    }
}

@Composable
fun DevicesScreen(container: AppContainer, vm: DevicesViewModel, onBack: () -> Unit) {
    StepScreen(stringResource(R.string.devices_title), onBack = onBack) {
        if (vm.lostNote) Alert(stringResource(R.string.devices_lost_note))
        ErrorText(vm.error?.let { errorText(it) })
        val c = vm.confirming
        if (c != null) {
            Column(
                Modifier.fillMaxWidth().clip(RoundedCornerShape(16.dp)).background(MaterialTheme.colorScheme.surfaceContainerHigh).padding(16.dp),
                verticalArrangement = Arrangement.spacedBy(8.dp),
            ) {
                Text(stringResource(R.string.devices_revoke_title, c.name), style = MaterialTheme.typography.titleMedium)
                Text(stringResource(R.string.devices_revoke_body), style = MaterialTheme.typography.bodyMedium)
                Row(
                    Modifier.fillMaxWidth().heightIn(min = 48.dp).toggleable(vm.lost, role = Role.Checkbox) { vm.lost = it },
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    Checkbox(checked = vm.lost, onCheckedChange = null)
                    Text(stringResource(R.string.devices_lost), Modifier.padding(start = 8.dp))
                }
                PrimaryButton(stringResource(R.string.devices_revoke), vm::revoke)
                TextButton(onClick = vm::cancel) { Text(stringResource(R.string.action_cancel)) }
            }
        }
        vm.devices?.forEach { d ->
            Row(Modifier.fillMaxWidth().heightIn(min = 56.dp), verticalAlignment = Alignment.CenterVertically) {
                Column(Modifier.weight(1f)) {
                    Text(if (d.current) stringResource(R.string.devices_this, d.name) else d.name, style = MaterialTheme.typography.bodyLarge)
                    Text(
                        stringResource(R.string.devices_last_seen, whenOf(d.lastSeenAt, container.clock)),
                        style = MaterialTheme.typography.bodySmall,
                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                    )
                }
                if (!d.current && vm.confirming == null) {
                    val desc = stringResource(R.string.devices_revoke_of, d.name)
                    OutlinedButton(onClick = { vm.ask(d) }, modifier = Modifier.semantics { contentDescription = desc }) {
                        Text(stringResource(R.string.devices_revoke))
                    }
                }
            }
        }
        vm.revoked.forEach { d ->
            Text(stringResource(R.string.devices_revoked, d.name), style = MaterialTheme.typography.bodyLarge, color = MaterialTheme.colorScheme.onSurfaceVariant)
        }
    }
}

// ---------------------------------------------------------------- Emergency Kit

class KitViewModel(private val container: AppContainer) : ViewModel() {
    var password by mutableStateOf("")
    var kit by mutableStateOf<EmergencyKit?>(null)
        private set
    var qr by mutableStateOf<QrMatrix?>(null)
        private set
    var busy by mutableStateOf(false)
        private set
    var error by mutableStateOf<UiError?>(null)
        private set

    fun show() {
        if (busy) return
        busy = true
        error = null
        viewModelScope.launch {
            try {
                val k = container.client.emergencyKit(password)
                qr = container.client.qrMatrix(k.qr)
                kit = k
            } catch (e: Exception) {
                error = UiError.Thrown(e)
            } finally {
                password = ""
                busy = false
            }
        }
    }
}

/** O Emergency Kit, só depois da senha mestra; a senha nunca aparece. */
@Composable
fun KitScreen(container: AppContainer, vm: KitViewModel, onBack: () -> Unit) {
    val kit = vm.kit
    StepScreen(stringResource(R.string.settings_kit), onBack = onBack, body = if (kit == null) stringResource(R.string.kit_settings_body) else null) {
        if (kit == null) {
            PasswordInput(vm.password, { vm.password = it }, stringResource(R.string.password_field))
            ErrorText(vm.error?.let { errorText(it) })
            PrimaryButton(stringResource(R.string.kit_show), vm::show, busy = vm.busy, enabled = vm.password.isNotEmpty())
            return@StepScreen
        }
        val copy = rememberCopy(container)
        Field(stringResource(R.string.label_server), kit.serverUrl)
        Field(stringResource(R.string.field_email), kit.email)
        Field(stringResource(R.string.field_secret_key), kit.secretKey, mono = true)
        val skLabel = stringResource(R.string.field_secret_key)
        TextButton(onClick = { copy(skLabel, kit.secretKey) }) {
            Text(stringResource(R.string.gen_copy))
        }
        vm.qr?.let { QrCode(it, stringResource(R.string.kit_qr)) }
    }
}

@Composable
private fun Field(label: String, value: String, mono: Boolean = false) {
    Column {
        Text(label, style = MaterialTheme.typography.labelMedium, color = MaterialTheme.colorScheme.onSurfaceVariant)
        Text(value, style = MaterialTheme.typography.bodyLarge.copy(fontFamily = if (mono) FontFamily.Monospace else FontFamily.Default))
    }
}

/** Desenha os módulos com margem branca, sempre preto no branco (os leitores pedem contraste). */
@Composable
fun QrCode(m: QrMatrix, description: String) {
    val n = m.size.toInt()
    Canvas(
        Modifier.widthIn(max = 280.dp).fillMaxWidth().aspectRatio(1f).clip(RoundedCornerShape(12.dp)).background(Color.White)
            .semantics { contentDescription = description },
    ) {
        val quiet = 4
        val cell = size.width / (n + 2 * quiet)
        for (y in 0 until n) for (x in 0 until n) {
            if (m.modules[y * n + x].toInt() == 1) {
                drawRect(Color.Black, Offset((x + quiet) * cell, (y + quiet) * cell), Size(cell + 0.5f, cell + 0.5f))
            }
        }
    }
}

// ---------------------------------------------------------------- Integridade

class IntegrityViewModel(private val container: AppContainer) : ViewModel() {
    var info by mutableStateOf<IntegrityInfo?>(null)
        private set

    init {
        viewModelScope.launch { info = runCatching { container.client.integrity() }.getOrNull() }
    }
}

@Composable
fun IntegrityScreen(container: AppContainer, vm: IntegrityViewModel, onBack: () -> Unit) {
    val copy = rememberCopy(container)
    StepScreen(stringResource(R.string.settings_integrity), onBack = onBack, body = stringResource(R.string.integrity_body)) {
        val info = vm.info ?: return@StepScreen
        if (info.singleDevice) Note(stringResource(R.string.integrity_single))
        info.vaults.forEach { v ->
            Column(
                Modifier.fillMaxWidth().clip(RoundedCornerShape(20.dp)).background(MaterialTheme.colorScheme.surfaceContainerHigh).padding(16.dp),
                verticalArrangement = Arrangement.spacedBy(6.dp),
            ) {
                Text(v.name, style = MaterialTheme.typography.titleMedium, modifier = Modifier.semantics { heading() })
                Text(v.code, style = MaterialTheme.typography.headlineSmall.copy(fontFamily = FontFamily.Monospace))
                Text(
                    v.lastCompared?.let { stringResource(R.string.integrity_compared, dateOf(it, container.clock)) }
                        ?: stringResource(R.string.integrity_never),
                    style = MaterialTheme.typography.bodySmall,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                )
                val fork = v.fork
                if (fork != null || v.frozen) {
                    Alert(stringResource(R.string.integrity_fork))
                    if (fork != null) {
                        Text(stringResource(R.string.integrity_fork_seqs, fork.mineSeq.toInt(), fork.theirsSeq.toInt()), style = MaterialTheme.typography.bodySmall)
                        val label = stringResource(R.string.integrity_proof)
                        TextButton(onClick = { copy(label, fork.proof) }) { Text(stringResource(R.string.action_copy, label.lowercase())) }
                    }
                } else if (v.needsComparison) {
                    Text(stringResource(R.string.integrity_due), color = MaterialTheme.colorScheme.error, style = MaterialTheme.typography.bodyMedium)
                }
            }
        }
    }
}

// ---------------------------------------------------------------- sair da conta

class SignOutViewModel(private val container: AppContainer, private val onSignedOut: () -> Unit) : ViewModel() {
    /** Alterações na fila; `null` até contar. */
    var pending by mutableStateOf<Long?>(null)
        private set

    /** Já confirmou uma vez e há alterações: falta a segunda confirmação. */
    var secondStep by mutableStateOf(false)
        private set
    var busy by mutableStateOf(false)
        private set

    init {
        viewModelScope.launch { pending = runCatching { container.client.pendingChanges().toLong() }.getOrDefault(0) }
    }

    fun confirm() {
        if ((pending ?: 0) > 0 && !secondStep) {
            secondStep = true
            return
        }
        signOut()
    }

    private fun signOut() {
        if (busy) return
        busy = true
        // No escopo do app: a tela some no meio (o cofre trava).
        container.appScope.launch {
            runCatching { container.signOut() }
            onSignedOut()
        }
    }
}

@Composable
fun SignOutScreen(vm: SignOutViewModel, onBack: () -> Unit) {
    StepScreen(stringResource(R.string.signout_title), onBack = onBack, body = stringResource(R.string.signout_body)) {
        val n = vm.pending ?: return@StepScreen
        if (vm.secondStep) {
            Alert(stringResource(R.string.signout_pending, n.toInt()))
            PrimaryButton(stringResource(R.string.signout_pending_confirm), vm::confirm, busy = vm.busy)
        } else {
            PrimaryButton(stringResource(R.string.signout_confirm), vm::confirm, busy = vm.busy)
        }
        TextButton(onClick = onBack) { Text(stringResource(R.string.action_cancel)) }
    }
}

// ---------------------------------------------------------------- celular revogado

/** O desktop revogou este celular: não sincroniza nem envia a fila; só resta sair. */
@Composable
fun RevokedScreen(container: AppContainer, onSignedOut: () -> Unit) {
    val scope = rememberCoroutineScope()
    var busy by androidx.compose.runtime.remember { mutableStateOf(false) }
    StepScreen(stringResource(R.string.revoked_title), onBack = null, body = stringResource(R.string.revoked_body)) {
        PrimaryButton(stringResource(R.string.settings_sign_out), {
            busy = true
            scope.launch {
                runCatching { container.signOut() }
                onSignedOut()
            }
        }, busy = busy)
    }
}
