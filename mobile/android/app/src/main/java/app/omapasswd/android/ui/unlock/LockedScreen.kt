package app.omapasswd.android.ui.unlock

import androidx.compose.runtime.remember
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.material3.LocalContentColor
import androidx.compose.foundation.layout.Spacer
import app.omapasswd.android.ui.components.SecondaryButton
import app.omapasswd.android.ui.components.SealBadge
import app.omapasswd.android.ui.components.EntryPage
import androidx.activity.compose.LocalActivity
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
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
    EntryPage {
        SealBadge(Modifier.padding(top = 72.dp).align(Alignment.CenterHorizontally)) {
            if (vm.opening) {
                val label = stringResource(R.string.unlock_opening)
                CircularProgressIndicator(Modifier.size(40.dp).semantics { contentDescription = label }, color = LocalContentColor.current)
            } else {
                Icon(painterResource(R.drawable.ic_lock), contentDescription = null, modifier = Modifier.size(40.dp).testTag("lock"))
            }
        }
        Text(
            stringResource(R.string.locked_title),
            style = MaterialTheme.typography.headlineLarge,
            textAlign = TextAlign.Center,
            modifier = Modifier.padding(top = 8.dp).fillMaxWidth().semantics { heading() },
        )
        if (body.isNotEmpty()) {
            Text(
                body,
                style = MaterialTheme.typography.bodyMedium,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
                textAlign = TextAlign.Center,
                modifier = Modifier.fillMaxWidth().padding(bottom = 24.dp),
            )
        }
        // O painel da biometria é do sistema e cobre a parte de baixo.
        if (vm.prompting) return@EntryPage
        val field = remember { FocusRequester() }
        PasswordInput(
            vm.password,
            { vm.password = it },
            stringResource(R.string.password_field),
            Modifier.focusRequester(field),
            onDone = vm::unlock,
            isError = vm.error != null,
            placeholder = stringResource(R.string.unlock_password_hint),
        )
        ErrorText(vm.error?.let { errorText(it) })
        if (vm.waitMs > 0) {
            Text(
                stringResource(R.string.unlock_wait, ((vm.waitMs + 999) / 1000).toInt()),
                style = MaterialTheme.typography.bodyMedium,
                modifier = Modifier.semantics { liveRegion = LiveRegionMode.Polite },
            )
        }
        // Sem senha, o botão leva ao campo em vez de ficar apagado.
        PrimaryButton(
            stringResource(R.string.unlock_action),
            { if (vm.password.isEmpty()) field.requestFocus() else vm.unlock() },
            busy = vm.busy,
            enabled = vm.waitMs == 0L,
        )
        val biometric = stringResource(R.string.unlock_biometric)
        val note = when (vm.biometricBlock) {
            null -> {
                SecondaryButton(biometric, { activity?.let(vm::unlockWithBiometric) }, enabled = !vm.busy, icon = R.drawable.ic_fingerprint)
                R.string.unlock_biometric_note
            }
            BiometricBlock.Unavailable -> {
                SecondaryButton(biometric, {}, enabled = false, icon = R.drawable.ic_fingerprint)
                R.string.biometric_unavailable
            }
            BiometricBlock.Restarted -> R.string.biometric_restarted
            BiometricBlock.PasswordExpired -> R.string.biometric_expired
            BiometricBlock.NotEnabled -> null
        }
        if (note != null) {
            Spacer(Modifier.weight(1f))
            Text(
                stringResource(note),
                style = MaterialTheme.typography.bodySmall,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
                textAlign = TextAlign.Center,
                modifier = Modifier.fillMaxWidth(),
            )
        }
    }
}
