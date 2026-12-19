package app.omapasswd.android.ui

import androidx.activity.compose.LocalActivity
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.ui.res.stringResource
import androidx.lifecycle.compose.LifecycleResumeEffect
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.viewmodel.compose.viewModel
import app.omapasswd.android.AppContainer
import app.omapasswd.android.R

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
    when (gate) {
        null -> Unit
        Gate.NoScreenLock -> NoScreenLockScreen(onOpenSettings = {
            activity?.startActivity(container.deviceSecurity.lockSettingsIntent())
        })
        Gate.ScreenLockRemoved -> ScreenLockRemovedScreen(onEnterAgain = vm::reenter)
        Gate.NoAccount -> PendingScreen(stringResource(R.string.gate_enter))
        Gate.Locked -> PendingScreen(stringResource(R.string.gate_unlock))
        Gate.Unlocked -> {
            SecureWindow()
            MainScaffold(container)
        }
    }
}
