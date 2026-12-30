package app.omapasswd.android.ui

import androidx.compose.runtime.mutableStateOf
import app.omapasswd.android.ui.components.Relief
import androidx.compose.runtime.setValue
import androidx.activity.compose.LocalActivity
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.ui.Modifier
import androidx.compose.ui.input.pointer.PointerEventPass
import androidx.compose.ui.input.pointer.pointerInput
import androidx.lifecycle.ViewModelStore
import androidx.lifecycle.ViewModelStoreOwner
import androidx.lifecycle.compose.LifecycleResumeEffect
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.viewmodel.compose.LocalViewModelStoreOwner
import androidx.lifecycle.viewmodel.compose.viewModel
import app.omapasswd.android.AppContainer
import app.omapasswd.android.ui.components.Backdrop
import app.omapasswd.android.ui.enter.EnterFlow
import app.omapasswd.android.ui.enter.EnterViewModel
import app.omapasswd.android.ui.settings.RevokedScreen
import app.omapasswd.android.ui.unlock.LockedScreen
import app.omapasswd.android.ui.unlock.LockedViewModel

/** A raiz do app: escolhe entre os portões (D3) e as abas. */
@Composable
fun AppRoot(container: AppContainer) {
    val vm = viewModel { RootViewModel(container) }
    val gate by vm.gate.collectAsStateWithLifecycle()
    // A cada volta ao app: o bloqueio de tela pode ter sido removido lá fora.
    LifecycleResumeEffect(vm) {
        vm.refresh()
        onPauseOrDispose { }
    }
    val activity = LocalActivity.current
    // Qualquer toque reinicia a contagem de inatividade (D5).
    val touches = Modifier.pointerInput(container) {
        awaitPointerEventScope {
            while (true) {
                awaitPointerEvent(PointerEventPass.Initial)
                container.autoLock.touched()
            }
        }
    }
    // A força do fundo com o cofre aberto: a tela atual decide.
    var inside by remember { mutableStateOf(Relief.REST) }
    Box(Modifier.fillMaxSize().then(touches)) {
        Backdrop(
            when (gate) {
                Gate.Unlocked -> inside
                Gate.Locked -> Relief.LOCKED
                else -> Relief.ENTRY
            },
        )
        when (val g = gate) {
            null -> Unit
            Gate.NoScreenLock -> NoScreenLockScreen(onOpenSettings = {
                activity?.startActivity(container.deviceSecurity.lockSettingsIntent())
            })
            Gate.ScreenLockRemoved -> ScreenLockRemovedScreen(onEnterAgain = vm::reenter)
            Gate.NoAccount -> GateScope(vm.store(g)) {
                EnterFlow(viewModel { EnterViewModel(container, vm::entered) })
            }
            Gate.Revoked -> RevokedScreen(container, onSignedOut = vm::refresh)
            Gate.Locked -> GateScope(vm.store(g)) {
                LockedScreen(viewModel { LockedViewModel(container, vm::unlocked) })
            }
            Gate.Unlocked -> GateScope(vm.store(g)) {
                SecureWindow()
                MainScaffold(container, onSignedOut = vm::refresh, onRelief = { inside = it })
            }
        }
    }
}

/** Os ViewModels de dentro de um portão ficam no armazém dele. */
@Composable
private fun GateScope(store: ViewModelStore, content: @Composable () -> Unit) {
    val owner = remember(store) { object : ViewModelStoreOwner { override val viewModelStore = store } }
    CompositionLocalProvider(LocalViewModelStoreOwner provides owner, content = content)
}
