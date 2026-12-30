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
import app.omapasswd.android.ui.edit.Saved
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
import androidx.compose.ui.graphics.Color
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
import androidx.compose.material3.SnackbarDuration
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.ui.platform.LocalContext
import app.omapasswd.android.ui.generator.GeneratorScreen
import app.omapasswd.android.ui.generator.GeneratorViewModel
import app.omapasswd.android.ui.security.SecurityScreen
import app.omapasswd.android.ui.security.SecurityViewModel
import app.omapasswd.android.ui.settings.DevicesScreen
import app.omapasswd.android.ui.settings.DevicesViewModel
import app.omapasswd.android.ui.settings.IntegrityScreen
import app.omapasswd.android.ui.settings.IntegrityViewModel
import app.omapasswd.android.ui.settings.KitScreen
import app.omapasswd.android.ui.settings.KitViewModel
import app.omapasswd.android.ui.settings.SettingsNav
import app.omapasswd.android.ui.settings.SettingsViewModel
import app.omapasswd.android.ui.settings.SignOutScreen
import app.omapasswd.android.ui.settings.SignOutViewModel
import app.omapasswd.android.ui.share.InvitesScreen
import app.omapasswd.android.ui.share.InvitesViewModel
import app.omapasswd.android.ui.share.ShareScreen
import app.omapasswd.android.ui.share.ShareViewModel
import app.omapasswd.android.ui.vault.tell
import kotlinx.coroutines.launch
import androidx.compose.material3.adaptive.ExperimentalMaterial3AdaptiveApi
import androidx.compose.material3.adaptive.layout.AnimatedPane
import androidx.compose.material3.adaptive.layout.ListDetailPaneScaffoldRole
import androidx.compose.material3.adaptive.layout.PaneAdaptedValue
import androidx.compose.material3.adaptive.navigation.BackNavigationBehavior
import androidx.compose.material3.adaptive.navigation.NavigableListDetailPaneScaffold
import androidx.compose.material3.adaptive.navigation.rememberListDetailPaneScaffoldNavigator
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue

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
fun MainScaffold(container: AppContainer, onSignedOut: () -> Unit = {}) {
    val nav = rememberNavController()
    val entry by nav.currentBackStackEntryAsState()
    val current = Tab.entries.firstOrNull { tab -> entry?.destination?.hierarchy?.any { it.route == tab.route } == true } ?: Tab.Vault
    // A verificação completa de vazamentos ao destravar, se a última tem mais de 7 dias (D10).
    LaunchedEffect(container) { container.watchtower.checkIfDue() }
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
        // O fundo do AppRoot aparece por trás das abas.
        containerColor = Color.Transparent,
        contentColor = MaterialTheme.colorScheme.onBackground,
    ) {
        val snack = remember { SnackbarHostState() }
        val scope = rememberCoroutineScope()
        val res = LocalContext.current.resources
        val handoff = remember { Handoff() }
        val saved: (Saved) -> Unit = { s ->
            scope.launch {
                s.broughtBack?.let { snack.tell(res.getString(R.string.item_brought_back, it), SnackbarDuration.Long) }
                if (s.leaks > 0) snack.tell(res.getString(R.string.warn_breached, s.leaks.toInt()), SnackbarDuration.Long)
            }
        }
        CompositionLocalProvider(LocalSnackbar provides snack) {
            Box(Modifier.fillMaxSize()) {
                NavHost(nav, startDestination = Tab.Vault.route) {
                    vaultGraph(container, nav, handoff, saved)
                    composable(Tab.Generator.route) {
                        GeneratorScreen(
                            container,
                            viewModel { GeneratorViewModel(container) },
                            onSaveAsLogin = { pw ->
                                handoff.prefill = LoginPrefill(password = pw)
                                nav.tab(Tab.Vault)
                                nav.navigate(editRoute(null, null, ItemKind.LOGIN, handoff = true))
                            },
                            onLock = container.autoLock::button,
                        )
                    }
                    composable(Tab.Security.route) {
                        SecurityScreen(
                            container,
                            viewModel { SecurityViewModel(container) },
                            onChange = { nav.navigate(editRoute(it.vaultId, it.id, null)) },
                            onAdd2fa = { nav.navigate(VAULT_SCAN2FA) },
                            onOpenSettings = { nav.tab(Tab.Settings) },
                            onLock = container.autoLock::button,
                        )
                    }
                    settingsGraph(container, nav, onSignedOut)
                }
                SnackbarHost(snack, Modifier.align(Alignment.BottomCenter).safeDrawingPadding().padding(bottom = 72.dp))
            }
        }
    }
}

/**
 * O preenchimento de um login novo vindo do Gerador ou da leitura de 2FA. Fica
 * em memória e não nos argumentos da rota: a senha e o segredo 2FA não vão para
 * o estado salvo da navegação.
 */
private class Handoff {
    var prefill: LoginPrefill? = null

    /** O item que o cofre deve abrir ao voltar para a lista (depois de criar um). */
    var open by mutableStateOf<String?>(null)

    fun take(): LoginPrefill? = prefill.also { prefill = null }
}

/** A chave de um item no painel de detalhe: cofre e item. */
private fun itemKey(vaultId: String, itemId: String) = vaultId + "\n" + itemId

/** Volta para a lista do cofre e abre o item ao lado (ou por cima, no celular). */
private fun NavHostController.openItem(handoff: Handoff, vaultId: String, itemId: String) {
    handoff.open = itemKey(vaultId, itemId)
    popBackStack(VAULT_LIST, inclusive = false)
}

/**
 * Lista e detalhe do cofre (`ListDetailPaneScaffold`, D1): lado a lado em
 * telas expandidas, um por vez no celular. O item aberto fica no estado salvo
 * do navegador, então continua aberto ao girar ou estreitar a janela.
 */
@OptIn(ExperimentalMaterial3AdaptiveApi::class)
@Composable
private fun VaultPanes(container: AppContainer, nav: NavHostController, handoff: Handoff) {
    val navigator = rememberListDetailPaneScaffoldNavigator<String>()
    val scope = rememberCoroutineScope()
    val open = handoff.open
    LaunchedEffect(open) {
        if (open != null) {
            handoff.open = null
            navigator.navigateTo(ListDetailPaneScaffoldRole.Detail, open)
        }
    }
    val twoPanes = navigator.scaffoldValue[ListDetailPaneScaffoldRole.List] == PaneAdaptedValue.Expanded &&
        navigator.scaffoldValue[ListDetailPaneScaffoldRole.Detail] == PaneAdaptedValue.Expanded
    val key = navigator.currentDestination?.takeIf { it.pane == ListDetailPaneScaffoldRole.Detail }?.contentKey
    val back: () -> Unit = { scope.launch { navigator.navigateBack(BackNavigationBehavior.PopUntilContentChange) } }
    // O item sumiu: esvazia o painel, em vez de voltar ao item visto antes dele.
    val close: () -> Unit = {
        scope.launch {
            while (navigator.currentDestination?.pane == ListDetailPaneScaffoldRole.Detail) {
                if (!navigator.navigateBack(BackNavigationBehavior.PopLatest)) break
            }
        }
    }
    NavigableListDetailPaneScaffold(
        navigator = navigator,
        defaultBackBehavior = BackNavigationBehavior.PopUntilContentChange,
        listPane = {
            AnimatedPane {
                VaultScreen(
                    container,
                    viewModel { VaultViewModel(container) },
                    onOpen = { s -> scope.launch { navigator.navigateTo(ListDetailPaneScaffoldRole.Detail, itemKey(s.vaultId, s.id)) } },
                    onNew = { kind, vaultId ->
                        when (kind) {
                            NewKind.Totp -> nav.navigate(VAULT_SCAN2FA)
                            NewKind.Password -> nav.tab(Tab.Generator)
                            else -> nav.navigate(editRoute(vaultId, null, kind.kind))
                        }
                    },
                    onLock = container.autoLock::button,
                    onShare = { nav.navigate("vault/share/" + Uri.encode(it)) },
                    onInvites = { nav.navigate(VAULT_INVITES) },
                    selected = { twoPanes && key == itemKey(vaultId, id) },
                )
            }
        },
        detailPane = {
            AnimatedPane {
                if (key == null) {
                    Box(Modifier.fillMaxSize().padding(32.dp), contentAlignment = Alignment.Center) {
                        Text(
                            stringResource(R.string.vault_pick_item),
                            style = MaterialTheme.typography.bodyLarge,
                            color = MaterialTheme.colorScheme.onSurfaceVariant,
                        )
                    }
                } else {
                    val (v, i) = key.split("\n", limit = 2)
                    ItemScreen(
                        container,
                        viewModel(key = "item:$key") { ItemViewModel(container, v, i) },
                        onBack = back,
                        onGone = close,
                        onEdit = { nav.navigate(editRoute(v, i, null)) },
                        onOpenSecurity = { nav.tab(Tab.Security) },
                        showBack = !twoPanes,
                    )
                }
            }
        },
    )
}

private const val VAULT_LIST = "vault/list"
private const val VAULT_SCAN2FA = "vault/scan2fa"
private const val VAULT_INVITES = "vault/invites"
private const val SETTINGS_HOME = "settings/home"
private const val SETTINGS_TRASH = "settings/trash"
private const val SETTINGS_DEVICES = "settings/devices"
private const val SETTINGS_KIT = "settings/kit"
private const val SETTINGS_INTEGRITY = "settings/integrity"
private const val SETTINGS_SIGN_OUT = "settings/sign-out"

private fun editRoute(vaultId: String?, itemId: String?, kind: ItemKind?, handoff: Boolean = false): String {
    val q = listOfNotNull(
        vaultId?.let { "v=" + Uri.encode(it) },
        itemId?.let { "i=" + Uri.encode(it) },
        kind?.let { "kind=" + it.name },
        "handoff=1".takeIf { handoff },
    )
    return "vault/edit?" + q.joinToString("&")
}

/** Leva para outra aba guardando a pilha da atual. */
private fun NavHostController.tab(tab: Tab) = navigate(tab.route) {
    popUpTo(graph.findStartDestination().id) { saveState = true }
    launchSingleTop = true
    restoreState = true
}

private fun NavGraphBuilder.vaultGraph(container: AppContainer, nav: NavHostController, handoff: Handoff, saved: (Saved) -> Unit) {
    navigation(startDestination = VAULT_LIST, route = Tab.Vault.route) {
        composable(VAULT_LIST) { VaultPanes(container, nav, handoff) }
        composable(
            "vault/edit?v={v}&i={i}&kind={kind}&handoff={handoff}",
            arguments = listOf("v", "i", "kind", "handoff").map { name ->
                navArgument(name) {
                    type = NavType.StringType
                    nullable = true
                    defaultValue = null
                }
            },
        ) { entry ->
            val a = entry.arguments
            val itemId = a?.getString("i")
            EditScreen(
                viewModel {
                    EditViewModel(
                        container,
                        a?.getString("v"),
                        itemId,
                        a?.getString("kind")?.let(ItemKind::valueOf),
                        if (a?.getString("handoff") != null) handoff.take() else null,
                        onSaved = { s ->
                            if (itemId != null) {
                                // Editar volta para onde estava (o item, a Segurança).
                                nav.popBackStack()
                            } else {
                                nav.openItem(handoff, s.vaultId, s.itemId)
                            }
                            saved(s)
                        },
                    )
                },
                onClose = { nav.popBackStack() },
            )
        }
        composable(VAULT_SCAN2FA) {
            Scan2faScreen(
                viewModel {
                    Scan2faViewModel(container) { v, i -> nav.openItem(handoff, v, i) }
                },
                onBack = { nav.popBackStack() },
                onNewLogin = { p ->
                    handoff.prefill = p
                    nav.navigate(editRoute(null, null, ItemKind.LOGIN, handoff = true)) { popUpTo(VAULT_LIST) }
                },
            )
        }
        composable("vault/share/{v}", arguments = listOf(navArgument("v") { type = NavType.StringType })) { entry ->
            val v = entry.arguments?.getString("v")!!
            ShareScreen(viewModel { ShareViewModel(container, v) }, onBack = { nav.popBackStack() })
        }
        composable(VAULT_INVITES) {
            InvitesScreen(viewModel { InvitesViewModel(container) }, onBack = { nav.popBackStack() })
        }
    }
}

private fun NavGraphBuilder.settingsGraph(container: AppContainer, nav: NavHostController, onSignedOut: () -> Unit) {
    val back: () -> Unit = { nav.popBackStack() }
    navigation(startDestination = SETTINGS_HOME, route = Tab.Settings.route) {
        composable(SETTINGS_HOME) {
            SettingsScreen(
                container,
                viewModel { SettingsViewModel(container) },
                SettingsNav(
                    trash = { nav.navigate(SETTINGS_TRASH) },
                    devices = { nav.navigate(SETTINGS_DEVICES) },
                    kit = { nav.navigate(SETTINGS_KIT) },
                    integrity = { nav.navigate(SETTINGS_INTEGRITY) },
                    signOut = { nav.navigate(SETTINGS_SIGN_OUT) },
                ),
            )
        }
        composable(SETTINGS_TRASH) { TrashScreen(container, viewModel { TrashViewModel(container) }, onBack = back) }
        composable(SETTINGS_DEVICES) { DevicesScreen(container, viewModel { DevicesViewModel(container) }, onBack = back) }
        composable(SETTINGS_KIT) { KitScreen(container, viewModel { KitViewModel(container) }, onBack = back) }
        composable(SETTINGS_INTEGRITY) { IntegrityScreen(container, viewModel { IntegrityViewModel(container) }, onBack = back) }
        composable(SETTINGS_SIGN_OUT) { SignOutScreen(viewModel { SignOutViewModel(container, onSignedOut) }, onBack = back) }
    }
}
