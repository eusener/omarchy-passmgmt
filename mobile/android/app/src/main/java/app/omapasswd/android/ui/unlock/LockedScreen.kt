package app.omapasswd.android.ui.unlock

import androidx.activity.compose.LocalActivity
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import app.omapasswd.android.R
import app.omapasswd.android.lock.LockReason
import app.omapasswd.android.platform.BiometricBlock
import app.omapasswd.android.ui.components.ErrorText
import app.omapasswd.android.ui.components.PasswordInput
import app.omapasswd.android.ui.components.PrimaryButton
import app.omapasswd.android.ui.components.StepScreen
import app.omapasswd.android.ui.enter.errorText
import kotlinx.coroutines.delay

/** "Cofre travado", como no mockup Unlock. Não há opção de FIDO2 no celular. */
@Composable
fun LockedScreen(vm: LockedViewModel) {
    val activity = LocalActivity.current
    LaunchedEffect(vm) { vm.autoPrompt(activity) }
    // O atraso vem do `core`; a tela só conta o tempo até a próxima tentativa.
    val waiting = vm.waitMs > 0
    LaunchedEffect(waiting) {
        while (vm.waitMs > 0) {
            delay(minOf(vm.waitMs, 1000L))
            vm.refreshWait()
        }
    }
    val reason by vm.reason.collectAsStateWithLifecycle()
    val why = when (reason) {
        LockReason.ScreenOff -> R.string.locked_screen_off
        LockReason.Left -> R.string.locked_left
        LockReason.Inactivity -> R.string.locked_inactivity
        LockReason.Button -> R.string.locked_button
        LockReason.UnlockChanged -> R.string.locked_unlock_changed
        null -> null
    }
    val body = listOfNotNull(why?.let { stringResource(it) }, vm.email).joinToString(" ")
    StepScreen(stringResource(R.string.locked_title), onBack = null, body = body.ifEmpty { null }) {
        Box(
            Modifier.padding(vertical = 8.dp).size(96.dp).clip(CircleShape).background(MaterialTheme.colorScheme.primaryContainer).align(Alignment.CenterHorizontally),
            contentAlignment = Alignment.Center,
        ) {
            if (vm.opening) {
                val label = stringResource(R.string.unlock_opening)
                CircularProgressIndicator(Modifier.size(40.dp).semantics { contentDescription = label }, color = MaterialTheme.colorScheme.onPrimaryContainer)
            } else {
                Icon(painterResource(R.drawable.ic_lock), contentDescription = null, tint = MaterialTheme.colorScheme.onPrimaryContainer, modifier = Modifier.size(40.dp).testTag("lock"))
            }
        }
        // O painel da biometria é do sistema e cobre a parte de baixo.
        if (vm.prompting) return@StepScreen
        PasswordInput(vm.password, { vm.password = it }, stringResource(R.string.password_field), onDone = vm::unlock, isError = vm.error != null)
        ErrorText(vm.error?.let { errorText(it) })
        if (vm.waitMs > 0) {
            Text(
                stringResource(R.string.unlock_wait, ((vm.waitMs + 999) / 1000).toInt()),
                style = MaterialTheme.typography.bodyMedium,
                modifier = Modifier.semantics { liveRegion = LiveRegionMode.Polite },
            )
        }
        PrimaryButton(stringResource(R.string.unlock_action), vm::unlock, busy = vm.busy, enabled = vm.waitMs == 0L && vm.password.isNotEmpty())
        when (vm.biometricBlock) {
            null -> {
                OutlinedButton(
                    onClick = { activity?.let(vm::unlockWithBiometric) },
                    enabled = !vm.busy,
                    modifier = Modifier.fillMaxWidth().heightIn(min = 56.dp),
                ) {
                    Icon(painterResource(R.drawable.ic_fingerprint), contentDescription = null)
                    Text(stringResource(R.string.unlock_biometric), modifier = Modifier.padding(start = 8.dp))
                }
                Note(stringResource(R.string.unlock_biometric_note))
            }
            BiometricBlock.Unavailable -> {
                OutlinedButton(onClick = {}, enabled = false, modifier = Modifier.fillMaxWidth().heightIn(min = 56.dp)) {
                    Icon(painterResource(R.drawable.ic_fingerprint), contentDescription = null)
                    Text(stringResource(R.string.unlock_biometric), modifier = Modifier.padding(start = 8.dp))
                }
                Note(stringResource(R.string.biometric_unavailable))
            }
            BiometricBlock.Restarted -> Note(stringResource(R.string.biometric_restarted))
            BiometricBlock.PasswordExpired -> Note(stringResource(R.string.biometric_expired))
            BiometricBlock.NotEnabled -> Unit
        }
    }
}

@Composable
private fun Note(text: String) {
    Text(text, style = MaterialTheme.typography.bodySmall, color = MaterialTheme.colorScheme.onSurfaceVariant)
}
