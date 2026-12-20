package app.omapasswd.android.ui.security

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawingPadding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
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
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import androidx.lifecycle.ViewModel
import androidx.lifecycle.viewModelScope
import app.omapasswd.android.AppContainer
import app.omapasswd.android.R
import app.omapasswd.android.ui.theme.LocalExtraColors
import app.omapasswd.android.ui.vault.whenOf
import app.omapasswd.ffi.ItemSummary
import app.omapasswd.ffi.WatchtowerReport
import kotlinx.coroutines.launch

enum class Category(val label: Int, val hint: Int) {
    Breached(R.string.sec_breached, R.string.sec_breached_hint),
    Reused(R.string.sec_reused, R.string.sec_reused_hint),
    Weak(R.string.sec_weak, R.string.sec_weak_hint),
    No2fa(R.string.sec_no2fa, R.string.sec_no2fa_hint),
    Ignored(R.string.sec_ignored, R.string.sec_ignored_hint),
}

/** Uma linha da lista: o item, o motivo e a ação de correção. */
data class Finding(val item: ItemSummary, val why: Why)

sealed interface Why {
    data class Breached(val count: Long) : Why
    data class Reused(val others: List<String>) : Why
    data class Weak(val strength: Int) : Why
    data object No2fa : Why
    data object Ignored : Why
}

class SecurityViewModel(private val container: AppContainer) : ViewModel() {
    private val client get() = container.client
    var report by mutableStateOf<WatchtowerReport?>(null)
        private set
    var category by mutableStateOf<Category?>(null)
        private set
    var checking by mutableStateOf(false)
        private set
    val breachCheck get() = container.watchtower.breachCheck

    init {
        viewModelScope.launch { client.events.itemsVersion.collect { reload() } }
    }

    private suspend fun reload() {
        report = runCatching { client.watchtowerReport(breachCheck) }.getOrNull()
    }

    fun pick(c: Category) {
        category = if (category == c) null else c
    }

    fun checkNow() {
        if (checking) return
        checking = true
        viewModelScope.launch {
            report = runCatching { client.watchtowerCheck(true) }.getOrNull() ?: report
            checking = false
        }
    }

    fun ignore(item: ItemSummary, ignored: Boolean) {
        viewModelScope.launch {
            runCatching { client.watchtowerIgnore(item.vaultId, item.id, ignored) }
            reload()
        }
    }

    fun count(c: Category): Int = findings(c).size

    fun findings(c: Category): List<Finding> {
        val r = report ?: return emptyList()
        return when (c) {
            Category.Breached -> r.breached.map { Finding(it.item, Why.Breached(it.count.toLong())) }
            Category.Reused -> r.reused.flatMap { g ->
                g.items.map { s -> Finding(s, Why.Reused(g.items.filter { it != s }.map { it.title })) }
            }
            Category.Weak -> r.weak.map { Finding(it.item, Why.Weak(it.strength.toInt())) }
            Category.No2fa -> r.no2fa.map { Finding(it, Why.No2fa) }
            Category.Ignored -> r.ignored.map { Finding(it, Why.Ignored) }
        }
    }
}

/** A aba Segurança, como no mockup Watchtower (requisito "Watchtower no celular"). */
@Composable
fun SecurityScreen(
    container: AppContainer,
    vm: SecurityViewModel,
    onChange: (ItemSummary) -> Unit,
    onAdd2fa: (ItemSummary) -> Unit,
    onOpenSettings: () -> Unit,
    onLock: () -> Unit,
) {
    val report = vm.report
    Column(
        Modifier.fillMaxSize().safeDrawingPadding().verticalScroll(rememberScrollState()).padding(16.dp),
        verticalArrangement = Arrangement.spacedBy(12.dp),
    ) {
        Row(verticalAlignment = Alignment.CenterVertically) {
            Text(
                stringResource(R.string.nav_security),
                style = MaterialTheme.typography.displaySmall,
                modifier = Modifier.weight(1f).semantics { heading() },
            )
            IconButton(onClick = onLock) {
                Icon(painterResource(R.drawable.ic_lock), contentDescription = stringResource(R.string.action_lock))
            }
        }
        if (!vm.breachCheck) {
            Text(stringResource(R.string.sec_off), style = MaterialTheme.typography.bodyMedium)
            TextButton(onClick = onOpenSettings) { Text(stringResource(R.string.nav_settings)) }
        } else {
            Row(verticalAlignment = Alignment.CenterVertically) {
                Text(
                    report?.lastCheck?.let { stringResource(R.string.sec_last_check, whenOf(it, container.clock)) }
                        ?: stringResource(R.string.sec_never),
                    style = MaterialTheme.typography.bodyMedium,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                    modifier = Modifier.weight(1f),
                )
                TextButton(onClick = vm::checkNow, enabled = !vm.checking) {
                    Text(stringResource(if (vm.checking) R.string.sec_checking else R.string.sec_check_now))
                }
            }
            report?.error?.let { Text(stringResource(R.string.sec_error, it), color = MaterialTheme.colorScheme.error) }
        }
        if (report == null) return@Column
        val cats = Category.entries.filter { it != Category.Breached || vm.breachCheck }
        cats.chunked(2).forEach { row ->
            Row(horizontalArrangement = Arrangement.spacedBy(12.dp)) {
                row.forEach { c -> CategoryCard(c, vm.count(c), vm.category == c, Modifier.weight(1f)) { vm.pick(c) } }
                if (row.size == 1) Box(Modifier.weight(1f))
            }
        }
        val c = vm.category
        if (c == null) {
            Text(stringResource(R.string.sec_pick), color = MaterialTheme.colorScheme.onSurfaceVariant)
            return@Column
        }
        Text(stringResource(c.label), style = MaterialTheme.typography.titleMedium, modifier = Modifier.semantics { heading() })
        Text(stringResource(c.hint), style = MaterialTheme.typography.bodySmall, color = MaterialTheme.colorScheme.onSurfaceVariant)
        val list = vm.findings(c)
        if (list.isEmpty()) Text(stringResource(R.string.sec_nothing))
        list.forEach { f -> FindingRow(f, onChange, onAdd2fa, vm::ignore) }
    }
}

@Composable
private fun CategoryCard(c: Category, n: Int, selected: Boolean, modifier: Modifier, onClick: () -> Unit) {
    val x = LocalExtraColors.current
    val (bg, fg) = when {
        n == 0 || c == Category.Ignored -> MaterialTheme.colorScheme.surfaceContainerHigh to MaterialTheme.colorScheme.onSurface
        c == Category.Breached -> MaterialTheme.colorScheme.errorContainer to MaterialTheme.colorScheme.onErrorContainer
        c == Category.No2fa -> x.idContainer to MaterialTheme.colorScheme.onSurface
        else -> x.warnContainer to x.onWarnContainer
    }
    Column(
        modifier
            .clip(RoundedCornerShape(20.dp))
            .background(bg)
            .then(if (selected) Modifier.border(3.dp, MaterialTheme.colorScheme.primary, RoundedCornerShape(20.dp)) else Modifier)
            .semantics { this.selected = selected }
            .clickable(role = Role.Tab, onClick = onClick)
            .heightIn(min = 88.dp)
            .padding(16.dp),
    ) {
        Text("$n", style = MaterialTheme.typography.headlineMedium, color = fg)
        Text(stringResource(c.label), style = MaterialTheme.typography.labelLarge, color = fg)
    }
}

@Composable
private fun FindingRow(f: Finding, onChange: (ItemSummary) -> Unit, onAdd2fa: (ItemSummary) -> Unit, onIgnore: (ItemSummary, Boolean) -> Unit) {
    val names = listOf(R.string.strength_0, R.string.strength_1, R.string.strength_2, R.string.strength_3, R.string.strength_4)
    val why = when (val w = f.why) {
        is Why.Breached -> stringResource(R.string.sec_why_breached, w.count.toInt())
        is Why.Reused -> if (w.others.size == 1) stringResource(R.string.sec_why_reused, w.others[0]) else stringResource(R.string.sec_why_reused_many, w.others.size)
        is Why.Weak -> stringResource(R.string.sec_why_weak, stringResource(names[w.strength.coerceIn(0, 4)]))
        Why.No2fa -> stringResource(R.string.sec_why_no2fa)
        Why.Ignored -> f.item.detail
    }
    Row(Modifier.fillMaxWidth().heightIn(min = 64.dp), verticalAlignment = Alignment.CenterVertically) {
        Box(
            Modifier.size(40.dp).clip(RoundedCornerShape(12.dp)).background(MaterialTheme.colorScheme.surfaceContainerHigh),
            contentAlignment = Alignment.Center,
        ) { Text(f.item.title.take(1).uppercase()) }
        Column(Modifier.weight(1f).padding(horizontal = 12.dp)) {
            Text(f.item.title, style = MaterialTheme.typography.bodyLarge)
            Text(why, style = MaterialTheme.typography.bodySmall, color = MaterialTheme.colorScheme.onSurfaceVariant)
        }
        when (f.why) {
            Why.No2fa -> TextButton(onClick = { onAdd2fa(f.item) }) { Text(stringResource(R.string.sec_add)) }
            Why.Ignored -> TextButton(onClick = { onIgnore(f.item, false) }) { Text(stringResource(R.string.sec_unignore)) }
            else -> TextButton(onClick = { onChange(f.item) }) { Text(stringResource(R.string.sec_change)) }
        }
        if (f.why != Why.Ignored) {
            var menu by remember { mutableStateOf(false) }
            Box {
                IconButton(onClick = { menu = true }) {
                    Icon(painterResource(R.drawable.ic_more_vert), contentDescription = stringResource(R.string.sec_options, f.item.title))
                }
                DropdownMenu(expanded = menu, onDismissRequest = { menu = false }) {
                    DropdownMenuItem(text = { Text(stringResource(R.string.sec_ignore)) }, onClick = {
                        menu = false
                        onIgnore(f.item, true)
                    })
                }
            }
        }
    }
}
