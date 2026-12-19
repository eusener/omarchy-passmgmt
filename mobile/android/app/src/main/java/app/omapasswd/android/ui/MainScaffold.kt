package app.omapasswd.android.ui

import androidx.annotation.DrawableRes
import androidx.annotation.StringRes
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawingPadding
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.material3.adaptive.navigationsuite.NavigationSuiteScaffold
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import androidx.navigation.NavDestination.Companion.hierarchy
import androidx.navigation.NavGraph.Companion.findStartDestination
import androidx.navigation.compose.NavHost
import androidx.navigation.compose.composable
import androidx.navigation.compose.currentBackStackEntryAsState
import androidx.navigation.compose.rememberNavController
import app.omapasswd.android.AppContainer
import app.omapasswd.android.R
import app.omapasswd.android.ui.settings.SettingsScreen

/** As quatro abas do app destravado. */
enum class Tab(val route: String, @StringRes val label: Int, @DrawableRes val icon: Int, @DrawableRes val selectedIcon: Int) {
    Vault("vault", R.string.nav_vault, R.drawable.ic_lock, R.drawable.ic_lock_fill),
    Generator("generator", R.string.nav_generator, R.drawable.ic_password, R.drawable.ic_password_fill),
    Security("security", R.string.nav_security, R.drawable.ic_shield, R.drawable.ic_shield_fill),
    Settings("settings", R.string.nav_settings, R.drawable.ic_settings, R.drawable.ic_settings_fill),
}

/**
 * Barra inferior no celular e lateral no tablet (`NavigationSuiteScaffold`,
 * D1). Cada aba guarda sua pilha ao trocar.
 */
@Composable
fun MainScaffold(container: AppContainer) {
    val nav = rememberNavController()
    val entry by nav.currentBackStackEntryAsState()
    val current = Tab.entries.firstOrNull { tab -> entry?.destination?.hierarchy?.any { it.route == tab.route } == true } ?: Tab.Vault
    NavigationSuiteScaffold(
        navigationSuiteItems = {
            Tab.entries.forEach { tab ->
                val selected = tab == current
                item(
                    selected = selected,
                    onClick = {
                        nav.navigate(tab.route) {
                            popUpTo(nav.graph.findStartDestination().id) { saveState = true }
                            launchSingleTop = true
                            restoreState = true
                        }
                    },
                    icon = { Icon(painterResource(if (selected) tab.selectedIcon else tab.icon), contentDescription = null) },
                    label = { Text(stringResource(tab.label)) },
                )
            }
        },
    ) {
        NavHost(nav, startDestination = Tab.Vault.route) {
            composable(Tab.Vault.route) { TabTitle(Tab.Vault, container.autoLock::button) }
            composable(Tab.Generator.route) { TabTitle(Tab.Generator, container.autoLock::button) }
            composable(Tab.Security.route) { TabTitle(Tab.Security, container.autoLock::button) }
            composable(Tab.Settings.route) { SettingsScreen(container.language) }
        }
    }
}

/** O título de uma aba cujo conteúdo chega nos próximos grupos, com o botão "Travar". */
@Composable
fun TabTitle(tab: Tab, onLock: () -> Unit) {
    Column(Modifier.fillMaxSize().safeDrawingPadding().padding(16.dp)) {
        Row(verticalAlignment = Alignment.CenterVertically) {
            Text(
                stringResource(tab.label),
                style = MaterialTheme.typography.displaySmall,
                modifier = Modifier.weight(1f).semantics { heading() },
            )
            IconButton(onClick = onLock) {
                Icon(painterResource(R.drawable.ic_lock), contentDescription = stringResource(R.string.action_lock))
            }
        }
    }
}
