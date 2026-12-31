package app.omapasswd.android.ui.security

import androidx.compose.ui.unit.Dp
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.draw.shadow
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.foundation.layout.BoxWithConstraints
import app.omapasswd.android.ui.components.CardShadow
import app.omapasswd.android.ui.components.HeroShadow
import app.omapasswd.android.ui.components.SmallButton
import app.omapasswd.android.ui.components.LayerCard
import app.omapasswd.android.ui.components.LockButton
import app.omapasswd.android.ui.theme.card
import app.omapasswd.android.ui.components.cardLayer
import app.omapasswd.android.ui.components.readingWidth
import app.omapasswd.android.ui.components.ItemAvatar
import app.omapasswd.android.ui.components.LayerRow
import app.omapasswd.android.ui.components.LayerGroup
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
        Modifier.fillMaxSize().safeDrawingPadding().verticalScroll(rememberScrollState()).padding(16.dp).readingWidth(),
        verticalArrangement = Arrangement.spacedBy(16.dp),
    ) {
        Row(verticalAlignment = Alignment.CenterVertically) {
            Text(
                stringResource(R.string.nav_security),
                style = MaterialTheme.typography.headlineLarge,
                modifier = Modifier.weight(1f).semantics { heading() },
            )
            LockButton(onLock)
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
        Categories(vm)
        val c = vm.category
        if (c == null) {
            Text(stringResource(R.string.sec_pick), style = MaterialTheme.typography.bodyMedium, color = MaterialTheme.colorScheme.onSurfaceVariant)
            return@Column
        }
        Text(stringResource(c.hint), style = MaterialTheme.typography.bodyMedium, color = MaterialTheme.colorScheme.onSurfaceVariant)
        val list = vm.findings(c)
        if (list.isEmpty()) LayerCard { Text(stringResource(R.string.sec_nothing), style = MaterialTheme.typography.bodyMedium) }
        LayerGroup { list.forEach { f -> row { FindingRow(f, onChange, onAdd2fa, vm::ignore) } } }
    }
}

/** "Vazadas" na largura toda; as outras três lado a lado, se couberem, e "Ignorados" embaixo. */
@Composable
private fun Categories(vm: SecurityViewModel) {
    val main = listOf(Category.Reused, Category.Weak, Category.No2fa)
    BoxWithConstraints {
        val three = LocalDensity.current.fontScale <= 1.15f && maxWidth >= 340.dp
        Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
            if (vm.breachCheck) CategoryCard(vm, Category.Breached, Modifier.fillMaxWidth(), 112.dp)
            for (cards in if (three) listOf(main) else (main + Category.Ignored).chunked(2)) {
                Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) { cards.forEach { CategoryCard(vm, it, Modifier.weight(1f), 96.dp) } }
            }
            if (three) IgnoredCard(vm)
        }
    }
}

@Composable
private fun Modifier.category(vm: SecurityViewModel, c: Category, background: Color, border: Color): Modifier {
    val on = vm.category == c
    val shape = MaterialTheme.shapes.card
    return shadow(if (c == Category.Breached) HeroShadow else CardShadow, shape)
        .background(background, shape)
        .then(if (on) Modifier.border(2.dp, border, shape) else Modifier)
        .semantics { selected = on }
        .clickable(role = Role.Tab) { vm.pick(c) }
}

@Composable
private fun CategoryCard(vm: SecurityViewModel, c: Category, modifier: Modifier, height: Dp) {
    val x = LocalExtraColors.current
    val scheme = MaterialTheme.colorScheme
    val n = vm.count(c)
    val (bg, fg, edge) = when {
        n == 0 || c == Category.Ignored -> Triple(scheme.cardLayer, scheme.onSurface, scheme.outline)
        c == Category.Breached -> Triple(scheme.errorContainer, scheme.onErrorContainer, scheme.error)
        c == Category.No2fa -> Triple(scheme.tertiaryContainer, scheme.onTertiaryContainer, scheme.tertiary)
        else -> Triple(x.warnContainer, x.onWarnContainer, x.warn)
    }
    val big = c == Category.Breached
    Column(
        modifier.category(vm, c, bg, edge).heightIn(min = height).padding(horizontal = if (big) 16.dp else 12.dp, vertical = 12.dp),
        verticalArrangement = Arrangement.SpaceBetween,
    ) {
        Text("$n", style = if (big) MaterialTheme.typography.displaySmall else MaterialTheme.typography.headlineLarge, color = fg)
        Text(stringResource(c.label), style = MaterialTheme.typography.bodyMedium, color = fg)
    }
}

/** Só existe no app: uma linha discreta, para não competir com as outras. */
@Composable
private fun IgnoredCard(vm: SecurityViewModel) {
    val scheme = MaterialTheme.colorScheme
    Row(
        Modifier.fillMaxWidth().category(vm, Category.Ignored, scheme.cardLayer, scheme.outline).heightIn(min = 48.dp).padding(horizontal = 16.dp, vertical = 12.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Text(stringResource(R.string.sec_ignored), style = MaterialTheme.typography.bodyMedium, modifier = Modifier.weight(1f))
        Text("${vm.count(Category.Ignored)}", style = MaterialTheme.typography.titleMedium)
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
    LayerRow(f.item.title, sub = why, start = 12.dp, leading = { ItemAvatar(f.item.icon) }, actions = {
        when (f.why) {
            Why.No2fa -> SmallButton(stringResource(R.string.sec_add), { onAdd2fa(f.item) })
            Why.Ignored -> SmallButton(stringResource(R.string.sec_unignore), { onIgnore(f.item, false) })
            else -> SmallButton(stringResource(R.string.sec_change), { onChange(f.item) })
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
    })
}
