package app.omapasswd.android.ui.scan2fa

import androidx.compose.ui.text.font.FontWeight
import app.omapasswd.android.ui.components.SectionTitle
import app.omapasswd.android.ui.components.SecondaryButton
import app.omapasswd.android.ui.components.SecretText
import app.omapasswd.android.ui.components.LayerCard
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import androidx.lifecycle.ViewModel
import androidx.lifecycle.viewModelScope
import app.omapasswd.android.AppContainer
import app.omapasswd.android.R
import app.omapasswd.android.ui.components.ErrorText
import app.omapasswd.android.ui.components.PrimaryButton
import app.omapasswd.android.ui.components.StepScreen
import app.omapasswd.android.ui.edit.LoginPrefill
import app.omapasswd.android.ui.enter.UiError
import app.omapasswd.android.ui.enter.errorText
import app.omapasswd.android.ui.qr.QrKind
import app.omapasswd.android.ui.qr.QrScanner
import app.omapasswd.ffi.ItemData
import app.omapasswd.ffi.ItemKind
import app.omapasswd.ffi.ItemSummary
import app.omapasswd.ffi.TotpCode
import app.omapasswd.ffi.TotpInfo
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch

/** A leitura de QR de 2FA (requisito "Ler QR de 2FA"). */
class Scan2faViewModel(private val container: AppContainer, private val onSaved: (String, String) -> Unit) : ViewModel() {
    private val client get() = container.client

    var secret by mutableStateOf<String?>(null)
        private set
    var info by mutableStateOf<TotpInfo?>(null)
        private set
    var code by mutableStateOf<TotpCode?>(null)
        private set
    var suggested by mutableStateOf(emptyList<ItemSummary>())
        private set
    var others by mutableStateOf(emptyList<ItemSummary>())
        private set
    var error by mutableStateOf<UiError?>(null)
        private set

    fun isKey(text: String) = runCatching { client.parseTotp(text) }.isSuccess

    fun read(text: String) {
        val parsed = try {
            client.parseTotp(text)
        } catch (_: Exception) {
            error = UiError.Text(R.string.scan2fa_invalid)
            return
        }
        secret = text
        info = parsed
        tick()
        viewModelScope.launch {
            val writable = client.vaults().filter { !it.readOnly }.map { it.vaultId }.toSet()
            val logins = client.listItems(null, "", listOf(ItemKind.LOGIN)).filter { it.vaultId in writable }
            val issuer = parsed.issuer?.lowercase()?.filter { it.isLetterOrDigit() }.orEmpty()
            val matches = { s: ItemSummary ->
                issuer.isNotEmpty() && s.title.lowercase().filter { it.isLetterOrDigit() }.let { t -> t.contains(issuer) || issuer.contains(t) && t.isNotEmpty() }
            }
            suggested = logins.filter(matches)
            others = logins.filterNot(matches)
        }
    }

    fun tick() {
        code = secret?.let { runCatching { client.totpCode(it) }.getOrNull() }
    }

    fun saveIn(s: ItemSummary) {
        val text = secret ?: return
        viewModelScope.launch {
            try {
                val item = client.getItem(s.vaultId, s.id)
                val login = item.data as ItemData.Login
                val saved = client.saveItem(item.copy(data = login.copy(totp = text)))
                onSaved(saved.vaultId, saved.id)
            } catch (e: Exception) {
                error = UiError.Thrown(e)
            }
        }
    }

    fun prefill() = LoginPrefill(title = info?.issuer.orEmpty(), username = info?.account.orEmpty(), totp = secret.orEmpty())
}

@Composable
fun Scan2faScreen(vm: Scan2faViewModel, onBack: () -> Unit, onNewLogin: (LoginPrefill) -> Unit) {
    val error = vm.error?.let { errorText(it) }
    val info = vm.info
    if (info == null) {
        StepScreen(stringResource(R.string.scan2fa_title), onBack = onBack) {
            QrScanner(
                setOf(QrKind.Totp),
                stringResource(R.string.scan2fa_hint),
                vm::read,
                wrongKindText = stringResource(R.string.scan2fa_wrong),
                acceptTyped = vm::isKey,
            )
            ErrorText(error)
        }
        return
    }
    LaunchedEffect(vm) {
        while (true) {
            delay(1000)
            vm.tick()
        }
    }
    val title = listOfNotNull(info.issuer, info.account).joinToString(" · ").ifEmpty { stringResource(R.string.scan2fa_found) }
    StepScreen(stringResource(R.string.scan2fa_found), onBack = onBack) {
        vm.code?.let {
            LayerCard(spacing = 8.dp) {
                Text(title, style = MaterialTheme.typography.bodyMedium, color = MaterialTheme.colorScheme.onSurfaceVariant)
                SecretText(it.code.chunked(3).joinToString(" "), style = MaterialTheme.typography.displaySmall.copy(fontWeight = FontWeight.Medium))
                Text(
                    stringResource(R.string.totp_remaining, it.remainingSecs.toInt()),
                    style = MaterialTheme.typography.bodySmall,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                )
            }
        }
        vm.suggested.forEach { s -> PrimaryButton(stringResource(R.string.scan2fa_save_in, s.title), { vm.saveIn(s) }) }
        SecondaryButton(stringResource(R.string.scan2fa_new_login), { onNewLogin(vm.prefill()) })
        if (vm.others.isNotEmpty()) {
            SectionTitle(stringResource(R.string.scan2fa_other_logins))
            vm.others.forEach { s -> SecondaryButton(stringResource(R.string.scan2fa_save_in, s.title), { vm.saveIn(s) }) }
        }
        ErrorText(error)
    }
}
