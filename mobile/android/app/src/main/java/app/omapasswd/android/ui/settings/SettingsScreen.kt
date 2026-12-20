package app.omapasswd.android.ui.settings

import androidx.activity.compose.LocalActivity
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawingPadding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.selection.selectableGroup
import androidx.compose.foundation.selection.toggleable
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.FilterChip
import androidx.compose.material3.Icon
import androidx.compose.material3.ListItem
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.RadioButton
import androidx.compose.material3.Switch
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
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import app.omapasswd.android.AppContainer
import app.omapasswd.android.R
import app.omapasswd.android.platform.AppLanguage
import app.omapasswd.android.ui.components.ErrorText
import app.omapasswd.android.ui.components.PasswordInput
import app.omapasswd.android.ui.components.PrimaryButton
import app.omapasswd.android.ui.enter.errorText
import app.omapasswd.android.ui.vault.timeOf
import app.omapasswd.ffi.SyncStatus

/** Para onde Ajustes leva. */
class SettingsNav(
    val trash: () -> Unit = {},
    val devices: () -> Unit = {},
    val kit: () -> Unit = {},
    val integrity: () -> Unit = {},
    val signOut: () -> Unit = {},
)

/** A aba Ajustes, como no mockup Settings (requisito "Ajustes no celular"). */
@Composable
fun SettingsScreen(container: AppContainer, vm: SettingsViewModel, nav: SettingsNav) {
    Column(Modifier.fillMaxSize().safeDrawingPadding().verticalScroll(rememberScrollState()).padding(vertical = 16.dp)) {
        Text(
            stringResource(R.string.nav_settings),
            style = MaterialTheme.typography.displaySmall,
            modifier = Modifier.padding(horizontal = 16.dp).semantics { heading() },
        )
        AccountCard(container, vm)

        Section(R.string.settings_lock)
        Toggle(stringResource(R.string.settings_lock_screen_off), stringResource(R.string.settings_lock_screen_off_sub), vm.onScreenOff, vm::screenOff)
        Toggle(stringResource(R.string.settings_lock_leave), stringResource(R.string.settings_lock_leave_sub), vm.onLeave, vm::leave)
        Text(stringResource(R.string.settings_lock_inactivity), style = MaterialTheme.typography.bodyLarge, modifier = Modifier.padding(start = 16.dp, top = 8.dp))
        Chips(listOf(1L, 5L, 10L, 30L), vm.inactivity, { stringResource(R.string.settings_minutes, it.toInt()) }, vm::inactivity)
        BiometricRow(vm)

        Section(R.string.settings_clipboard)
        Chips(listOf(30L, 60L, 90L, 120L), vm.clipboardSecs, { stringResource(R.string.settings_seconds, it.toInt()) }, vm::clipboard)

        Section(R.string.nav_security)
        Toggle(stringResource(R.string.settings_breach), stringResource(R.string.settings_breach_sub), vm.breachCheck, vm::breach)

        Section(R.string.settings_account)
        val others = vm.devices.filter { !it.current }.map { it.name }
        Row_(R.drawable.ic_phonelink_lock, stringResource(R.string.settings_devices), others.take(2).joinToString(", ").ifEmpty { null }, nav.devices)
        Row_(R.drawable.ic_key, stringResource(R.string.settings_kit), stringResource(R.string.settings_kit_sub), nav.kit)
        val integrity = when (vm.integritySummary) {
            IntegritySummary.Ok -> stringResource(R.string.settings_integrity_ok)
            IntegritySummary.Due -> stringResource(R.string.settings_integrity_due)
            IntegritySummary.Fork -> stringResource(R.string.settings_integrity_fork)
        }
        Row_(
            if (vm.integritySummary == IntegritySummary.Ok) R.drawable.ic_shield else R.drawable.ic_warning,
            stringResource(R.string.settings_integrity),
            integrity,
            nav.integrity,
        )
        Row_(R.drawable.ic_delete, stringResource(R.string.settings_trash), null, nav.trash)

        Section(R.string.settings_language)
        LanguagePicker(container.language)

        OutlinedButton(onClick = nav.signOut, modifier = Modifier.padding(16.dp).fillMaxWidth()) {
            Text(stringResource(R.string.settings_sign_out), color = MaterialTheme.colorScheme.error)
        }
    }
}

@Composable
private fun AccountCard(container: AppContainer, vm: SettingsViewModel) {
    val acc = vm.account ?: return
    val sync by container.client.events.state.collectAsStateWithLifecycle()
    Row(
        Modifier.padding(16.dp).fillMaxWidth().clip(RoundedCornerShape(24.dp)).background(MaterialTheme.colorScheme.surfaceContainerHigh).padding(16.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Box(Modifier.size(48.dp).clip(CircleShape).background(MaterialTheme.colorScheme.primary), contentAlignment = Alignment.Center) {
            Text(acc.email.take(1).uppercase(), color = MaterialTheme.colorScheme.onPrimary, style = MaterialTheme.typography.titleLarge)
        }
        Column(Modifier.weight(1f).padding(horizontal = 12.dp)) {
            Text(acc.email, style = MaterialTheme.typography.titleMedium)
            val at = sync.lastSyncAt?.let { timeOf(it, container.clock) }
            val state = when (sync.status) {
                SyncStatus.SYNCING -> stringResource(R.string.sync_syncing)
                SyncStatus.OFFLINE -> at?.let { stringResource(R.string.sync_offline, it) } ?: stringResource(R.string.sync_offline_never)
                SyncStatus.ERROR -> stringResource(R.string.sync_error, sync.message ?: "")
                SyncStatus.UPGRADE_REQUIRED -> stringResource(R.string.sync_upgrade)
                SyncStatus.REVOKED -> stringResource(R.string.sync_revoked)
                else -> at?.let { stringResource(R.string.sync_idle, it) } ?: stringResource(R.string.sync_idle_never)
            }
            Text(acc.serverUrl.removePrefix("https://") + " · " + state, style = MaterialTheme.typography.bodySmall, color = MaterialTheme.colorScheme.onSurfaceVariant)
        }
    }
    TextButton(onClick = vm::syncNow, enabled = !vm.syncing, modifier = Modifier.padding(start = 8.dp)) {
        Icon(painterResource(R.drawable.ic_sync), contentDescription = null)
        Text(stringResource(R.string.settings_sync_now), Modifier.padding(start = 8.dp))
    }
}

@Composable
private fun Section(label: Int) {
    Text(
        stringResource(label),
        style = MaterialTheme.typography.titleMedium,
        color = MaterialTheme.colorScheme.primary,
        modifier = Modifier.padding(start = 16.dp, top = 24.dp, bottom = 8.dp).semantics { heading() },
    )
}

@Composable
private fun Toggle(title: String, sub: String?, checked: Boolean, onChange: (Boolean) -> Unit, enabled: Boolean = true) {
    ListItem(
        headlineContent = { Text(title) },
        supportingContent = sub?.let { { Text(it) } },
        trailingContent = { Switch(checked = checked, onCheckedChange = null, enabled = enabled) },
        modifier = Modifier.toggleable(checked, enabled = enabled, role = Role.Switch, onValueChange = onChange),
    )
}

@Composable
private fun <T> Chips(options: List<T>, chosen: T, label: @Composable (T) -> String, onPick: (T) -> Unit) {
    FlowRow(Modifier.padding(horizontal = 16.dp).selectableGroup(), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
        options.forEach { o -> FilterChip(selected = o == chosen, onClick = { onPick(o) }, label = { Text(label(o)) }) }
    }
}

@Composable
private fun Row_(icon: Int, title: String, sub: String?, onClick: () -> Unit) {
    ListItem(
        headlineContent = { Text(title) },
        supportingContent = sub?.let { { Text(it) } },
        leadingContent = { Icon(painterResource(icon), contentDescription = null) },
        modifier = Modifier.clickable(role = Role.Button, onClick = onClick),
    )
}

@Composable
private fun BiometricRow(vm: SettingsViewModel) {
    val available = vm.biometricAvailable
    Toggle(
        stringResource(R.string.settings_biometric),
        if (available) stringResource(R.string.settings_biometric_sub) else stringResource(R.string.biometric_unavailable),
        vm.biometric || vm.askingPassword,
        enabled = available || vm.biometric,
        onChange = vm::biometricToggle,
    )
    if (vm.askingPassword) {
        val activity = LocalActivity.current
        Column(Modifier.padding(horizontal = 16.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
            Text(stringResource(R.string.settings_biometric_password), style = MaterialTheme.typography.bodyMedium)
            PasswordInput(vm.password, { vm.password = it }, stringResource(R.string.password_field))
            ErrorText(vm.error?.let { errorText(it) })
            PrimaryButton(stringResource(R.string.settings_biometric_on), { vm.enableBiometric(activity) }, enabled = vm.password.isNotEmpty())
            TextButton(onClick = vm::cancelBiometric) { Text(stringResource(R.string.action_cancel)) }
        }
    }
}

@Composable
private fun LanguagePicker(language: AppLanguage) {
    var chosen by remember { mutableStateOf(language.current()?.let(::normalize)) }
    Column(Modifier.selectableGroup()) {
        val options = listOf<Pair<String?, String>>(
            null to stringResource(R.string.language_system),
            "pt-BR" to stringResource(R.string.language_pt_br),
            "en" to stringResource(R.string.language_en),
        )
        options.forEach { (tag, label) ->
            ListItem(
                headlineContent = { Text(label) },
                leadingContent = { RadioButton(selected = chosen == tag, onClick = null) },
                modifier = Modifier.selectable(selected = chosen == tag, role = Role.RadioButton) {
                    chosen = tag
                    language.set(tag)
                },
            )
        }
    }
}

/** "pt-BR", "pt" e "en-US" viram as opções do seletor. */
private fun normalize(tag: String): String? = AppLanguage.SUPPORTED.firstOrNull { tag.startsWith(it.substringBefore('-')) }
