package app.omapasswd.android.ui

import android.net.Uri
import androidx.compose.foundation.layout.Box
import androidx.compose.material3.SnackbarHost
import androidx.compose.material3.SnackbarHostState
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.remember
import androidx.lifecycle.viewmodel.compose.viewModel
import androidx.navigation.NavGraphBuilder
import androidx.navigation.NavHostController
import androidx.navigation.NavType
import androidx.navigation.compose.navigation
import androidx.navigation.navArgument
import app.omapasswd.android.ui.edit.EditScreen
import app.omapasswd.android.ui.edit.EditViewModel
import app.omapasswd.android.ui.edit.LoginPrefill
import app.omapasswd.android.ui.item.ItemScreen
import app.omapasswd.android.ui.item.ItemViewModel
import app.omapasswd.android.ui.scan2fa.Scan2faScreen
import app.omapasswd.android.ui.scan2fa.Scan2faViewModel
import app.omapasswd.android.ui.trash.TrashScreen
import app.omapasswd.android.ui.trash.TrashViewModel
import app.omapasswd.android.ui.vault.LocalSnackbar
import app.omapasswd.android.ui.vault.NewKind
import app.omapasswd.android.ui.vault.VaultScreen
import app.omapasswd.android.ui.vault.VaultViewModel
import app.omapasswd.ffi.ItemKind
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
                    onClick = { nav.tab(tab) },
                    icon = { Icon(painterResource(if (selected) tab.selectedIcon else tab.icon), contentDescription = null) },
                    label = { Text(stringResource(tab.label)) },
                )
            }
        },
    ) {
        val snack = remember { SnackbarHostState() }
        CompositionLocalProvider(LocalSnackbar provides snack) {
            Box(Modifier.fillMaxSize()) {
                NavHost(nav, startDestination = Tab.Vault.route) {
                    vaultGraph(container, nav)
                    composable(Tab.Generator.route) { TabTitle(Tab.Generator, container.autoLock::button) }
                    composable(Tab.Security.route) { TabTitle(Tab.Security, container.autoLock::button) }
                    navigation(startDestination = SETTINGS_HOME, route = Tab.Settings.route) {
                        composable(SETTINGS_HOME) { SettingsScreen(container.language, onTrash = { nav.navigate(SETTINGS_TRASH) }) }
                        composable(SETTINGS_TRASH) {
                            TrashScreen(container, viewModel { TrashViewModel(container) }, onBack = { nav.popBackStack() })
                        }
                    }
                }
                SnackbarHost(snack, Modifier.align(Alignment.BottomCenter).safeDrawingPadding().padding(bottom = 72.dp))
            }
        }
    }
}

private const val VAULT_LIST = "vault/list"
private const val VAULT_SCAN2FA = "vault/scan2fa"
private const val SETTINGS_HOME = "settings/home"
private const val SETTINGS_TRASH = "settings/trash"

private fun itemRoute(vaultId: String, itemId: String) = "vault/item/${Uri.encode(vaultId)}/${Uri.encode(itemId)}"

private fun editRoute(vaultId: String?, itemId: String?, kind: ItemKind?, prefill: LoginPrefill? = null): String {
    val q = listOfNotNull(
        vaultId?.let { "v=" + Uri.encode(it) },
        itemId?.let { "i=" + Uri.encode(it) },
        kind?.let { "kind=" + it.name },
        prefill?.title?.let { "title=" + Uri.encode(it) },
        prefill?.username?.let { "user=" + Uri.encode(it) },
        prefill?.totp?.let { "totp=" + Uri.encode(it) },
    )
    return "vault/edit?" + q.joinToString("&")
}

/** Leva para outra aba guardando a pilha da atual. */
private fun NavHostController.tab(tab: Tab) = navigate(tab.route) {
    popUpTo(graph.findStartDestination().id) { saveState = true }
    launchSingleTop = true
    restoreState = true
}

private fun NavGraphBuilder.vaultGraph(container: AppContainer, nav: NavHostController) {
    navigation(startDestination = VAULT_LIST, route = Tab.Vault.route) {
        composable(VAULT_LIST) {
            VaultScreen(
                container,
                viewModel { VaultViewModel(container) },
                onOpen = { nav.navigate(itemRoute(it.vaultId, it.id)) },
                onNew = { kind, vaultId ->
                    when (kind) {
                        NewKind.Totp -> nav.navigate(VAULT_SCAN2FA)
                        NewKind.Password -> nav.tab(Tab.Generator)
                        else -> nav.navigate(editRoute(vaultId, null, kind.kind))
                    }
                },
                onLock = container.autoLock::button,
            )
        }
        composable(
            "vault/item/{v}/{i}",
            arguments = listOf(navArgument("v") { type = NavType.StringType }, navArgument("i") { type = NavType.StringType }),
        ) { entry ->
            val v = entry.arguments?.getString("v")!!
            val i = entry.arguments?.getString("i")!!
            ItemScreen(
                container,
                viewModel { ItemViewModel(container, v, i) },
                onBack = { nav.popBackStack() },
                onEdit = { nav.navigate(editRoute(v, i, null)) },
                onOpenSecurity = { nav.tab(Tab.Security) },
            )
        }
        composable(
            "vault/edit?v={v}&i={i}&kind={kind}&title={title}&user={user}&totp={totp}",
            arguments = listOf("v", "i", "kind", "title", "user", "totp").map { name ->
                navArgument(name) {
                    type = NavType.StringType
                    nullable = true
                    defaultValue = null
                }
            },
        ) { entry ->
            val a = entry.arguments
            val itemId = a?.getString("i")
            val prefill = a?.getString("totp")?.let { LoginPrefill(a.getString("title").orEmpty(), a.getString("user").orEmpty(), it) }
            EditScreen(
                viewModel {
                    EditViewModel(
                        container,
                        a?.getString("v"),
                        itemId,
                        a?.getString("kind")?.let(ItemKind::valueOf),
                        prefill,
                        onSaved = { v, i ->
                            nav.navigate(itemRoute(v, i)) {
                                // Editar volta ao item já aberto; criar troca a edição pelo item.
                                popUpTo(if (itemId != null) "vault/item/{v}/{i}" else VAULT_LIST) { inclusive = itemId != null }
                            }
                        },
                    )
                },
                onClose = { nav.popBackStack() },
            )
        }
        composable(VAULT_SCAN2FA) {
            Scan2faScreen(
                viewModel {
                    Scan2faViewModel(container) { v, i ->
                        nav.navigate(itemRoute(v, i)) { popUpTo(VAULT_LIST) }
                    }
                },
                onBack = { nav.popBackStack() },
                onNewLogin = { p ->
                    nav.navigate(editRoute(null, null, ItemKind.LOGIN, p)) { popUpTo(VAULT_LIST) }
                },
            )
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
