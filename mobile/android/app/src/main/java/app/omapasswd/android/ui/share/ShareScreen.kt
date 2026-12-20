package app.omapasswd.android.ui.share

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.FilterChip
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.unit.dp
import androidx.lifecycle.ViewModel
import androidx.lifecycle.viewModelScope
import app.omapasswd.android.AppContainer
import app.omapasswd.android.R
import app.omapasswd.android.ui.components.ErrorText
import app.omapasswd.android.ui.components.PrimaryButton
import app.omapasswd.android.ui.components.StepScreen
import app.omapasswd.android.ui.components.TextInput
import app.omapasswd.android.ui.enter.UiError
import app.omapasswd.android.ui.enter.errorText
import app.omapasswd.ffi.FfiException
import app.omapasswd.ffi.Member
import app.omapasswd.ffi.Permission
import app.omapasswd.ffi.ShareOutcome
import app.omapasswd.ffi.VaultMembers
import kotlinx.coroutines.launch

/** O convite à espera da conferência da impressão digital. */
data class Confirm(val email: String, val fingerprint: String)

class ShareViewModel(private val container: AppContainer, val vaultId: String) : ViewModel() {
    private val client get() = container.client
    var name by mutableStateOf("")
        private set
    var members by mutableStateOf<VaultMembers?>(null)
        private set
    var email by mutableStateOf("")
    var permission by mutableStateOf(Permission.WRITE)
    var confirm by mutableStateOf<Confirm?>(null)
        private set

    /** O e-mail cuja chave mudou: o convite parou (requisito "Chave do convidado mudou"). */
    var keyChanged by mutableStateOf<String?>(null)
        private set

    /** Convidados nesta visita: aparecem como "convite enviado" até a pessoa aceitar. */
    var invited by mutableStateOf(emptySet<String>())
        private set
    var busy by mutableStateOf(false)
        private set
    var error by mutableStateOf<UiError?>(null)
        private set

    init {
        viewModelScope.launch { reload() }
    }

    private suspend fun reload() {
        name = runCatching { client.vaults().firstOrNull { it.vaultId == vaultId }?.name }.getOrNull().orEmpty()
        try {
            members = client.vaultMembers(vaultId)
        } catch (e: Exception) {
            error = UiError.Thrown(e)
        }
    }

    fun invite() = work {
        val to = email.trim()
        when (val out = client.shareVault(vaultId, to, permission, null)) {
            is ShareOutcome.NeedsConfirmation -> confirm = Confirm(out.email, out.fingerprint)
            is ShareOutcome.Shared -> sent(out.email)
        }
    }

    fun confirmed() = work {
        val c = confirm ?: return@work
        val out = client.shareVault(vaultId, c.email, permission, c.fingerprint)
        confirm = null
        if (out is ShareOutcome.Shared) sent(out.email)
    }

    fun cancelConfirm() {
        confirm = null
    }

    private suspend fun sent(to: String) {
        invited = invited + to
        email = ""
        reload()
    }

    fun setPermission(m: Member, p: Permission) = work {
        client.setMemberPermission(vaultId, m.accountId, p)
        reload()
    }

    fun remove(m: Member) = work {
        client.removeMember(vaultId, m.accountId)
        reload()
    }

    private fun work(block: suspend () -> Unit) {
        if (busy) return
        busy = true
        error = null
        keyChanged = null
        viewModelScope.launch {
            try {
                block()
            } catch (_: FfiException.KeyChanged) {
                keyChanged = confirm?.email ?: email.trim()
                confirm = null
            } catch (e: Exception) {
                error = UiError.Thrown(e)
            } finally {
                busy = false
            }
        }
    }
}

fun permLabel(p: Permission) = when (p) {
    Permission.READ -> R.string.perm_read_long
    Permission.WRITE -> R.string.perm_write_long
    Permission.MANAGE -> R.string.perm_manage_long
}

/** O compartilhamento de um cofre, como no mockup Share (requisito "Compartilhar cofre no celular"). */
@Composable
fun ShareScreen(vm: ShareViewModel, onBack: () -> Unit) {
    val m = vm.members
    val subtitle = when {
        m == null -> vm.name
        m.members.size <= 1 -> stringResource(R.string.share_only_you, vm.name)
        else -> stringResource(R.string.share_people, vm.name, m.members.size)
    }
    StepScreen(stringResource(R.string.share_title), onBack = onBack, body = subtitle) {
        if (m == null) {
            ErrorText(vm.error?.let { errorText(it) })
            return@StepScreen
        }
        if (!m.canManage) {
            Note(stringResource(R.string.share_read_only_note))
        } else {
            if (m.members.size <= 1) Note(stringResource(R.string.share_personal_note))
            InviteForm(vm)
        }
        vm.keyChanged?.let { Alert(stringResource(R.string.share_key_changed, it)) }
        ErrorText(vm.error?.let { errorText(it) })
        vm.invited.firstOrNull()?.let { Text(stringResource(R.string.share_invited_note, it), style = MaterialTheme.typography.bodySmall) }
        Text(stringResource(R.string.share_members), style = MaterialTheme.typography.titleMedium, modifier = Modifier.semantics { heading() })
        m.members.forEach { member -> MemberRow(vm, member, m.canManage) }
    }
}

@Composable
private fun InviteForm(vm: ShareViewModel) {
    val c = vm.confirm
    if (c != null) {
        Column(
            Modifier.fillMaxWidth().clip(RoundedCornerShape(16.dp)).background(MaterialTheme.colorScheme.surfaceContainerHigh).padding(16.dp),
            verticalArrangement = Arrangement.spacedBy(8.dp),
        ) {
            Text(stringResource(R.string.share_confirm_title, c.email), style = MaterialTheme.typography.titleMedium)
            Text(stringResource(R.string.share_confirm_body, c.email), style = MaterialTheme.typography.bodyMedium)
            Text(c.fingerprint, style = MaterialTheme.typography.bodyLarge.copy(fontFamily = FontFamily.Monospace))
            PrimaryButton(stringResource(R.string.share_confirm_yes), vm::confirmed, enabled = !vm.busy)
            TextButton(onClick = vm::cancelConfirm) { Text(stringResource(R.string.action_cancel)) }
        }
        return
    }
    Text(stringResource(R.string.share_invite_title), style = MaterialTheme.typography.titleMedium, modifier = Modifier.semantics { heading() })
    TextInput(vm.email, { vm.email = it }, stringResource(R.string.field_email), keyboardType = KeyboardType.Email)
    FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
        listOf(Permission.READ to R.string.perm_read, Permission.WRITE to R.string.perm_write, Permission.MANAGE to R.string.perm_manage).forEach { (p, label) ->
            FilterChip(selected = vm.permission == p, onClick = { vm.permission = p }, label = { Text(stringResource(label)) })
        }
    }
    Text(stringResource(R.string.share_note), style = MaterialTheme.typography.bodySmall, color = MaterialTheme.colorScheme.onSurfaceVariant)
    PrimaryButton(stringResource(R.string.share_invite), vm::invite, enabled = !vm.busy && vm.email.contains('@'))
}

@Composable
private fun MemberRow(vm: ShareViewModel, m: Member, canManage: Boolean) {
    Row(Modifier.fillMaxWidth().heightIn(min = 56.dp), verticalAlignment = Alignment.CenterVertically) {
        Box(Modifier.size(40.dp).clip(CircleShape).background(MaterialTheme.colorScheme.primaryContainer), contentAlignment = Alignment.Center) {
            Text(m.email.take(1).uppercase(), color = MaterialTheme.colorScheme.onPrimaryContainer)
        }
        Column(Modifier.weight(1f).padding(horizontal = 12.dp)) {
            val title = when {
                m.you -> stringResource(R.string.share_you, m.email)
                m.email in vm.invited -> stringResource(R.string.share_invited, m.email)
                else -> m.email
            }
            Text(title, style = MaterialTheme.typography.bodyLarge)
            val role = if (m.creator) stringResource(R.string.share_creator) else stringResource(permLabel(m.permission))
            Text(role, style = MaterialTheme.typography.bodySmall, color = MaterialTheme.colorScheme.onSurfaceVariant)
        }
        if (canManage && !m.you) {
            var menu by remember { mutableStateOf(false) }
            Box {
                val desc = stringResource(R.string.share_change_of, m.email)
                OutlinedButton(onClick = { menu = true }, modifier = Modifier.semantics { contentDescription = desc }) {
                    Text(stringResource(R.string.share_change))
                }
                DropdownMenu(expanded = menu, onDismissRequest = { menu = false }) {
                    Permission.entries.forEach { p ->
                        DropdownMenuItem(text = { Text(stringResource(permLabel(p))) }, onClick = {
                            menu = false
                            vm.setPermission(m, p)
                        })
                    }
                    DropdownMenuItem(text = { Text(stringResource(R.string.share_remove)) }, onClick = {
                        menu = false
                        vm.remove(m)
                    })
                }
            }
        }
    }
}

@Composable
fun Note(text: String) {
    Text(
        text,
        style = MaterialTheme.typography.bodyMedium,
        modifier = Modifier.fillMaxWidth().clip(RoundedCornerShape(16.dp)).background(MaterialTheme.colorScheme.surfaceContainerHigh).padding(16.dp),
    )
}

@Composable
fun Alert(text: String) {
    Text(
        text,
        style = MaterialTheme.typography.bodyMedium,
        color = MaterialTheme.colorScheme.onErrorContainer,
        modifier = Modifier.fillMaxWidth().clip(RoundedCornerShape(16.dp)).background(MaterialTheme.colorScheme.errorContainer).padding(16.dp),
    )
}
