package app.omapasswd.android.ui.edit

import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.lifecycle.ViewModel
import androidx.lifecycle.viewModelScope
import app.omapasswd.android.AppContainer
import app.omapasswd.android.R
import app.omapasswd.android.ui.enter.UiError
import app.omapasswd.ffi.CardData
import app.omapasswd.ffi.FfiException
import app.omapasswd.ffi.IdentityData
import app.omapasswd.ffi.ItemData
import app.omapasswd.ffi.ItemKind
import app.omapasswd.ffi.ItemRecord
import app.omapasswd.ffi.LoginUrlRecord
import app.omapasswd.ffi.PasswordOptions
import app.omapasswd.ffi.VaultInfo
import app.omapasswd.ffi.WifiSecurity
import kotlinx.coroutines.launch

/** O que a leitura de QR de 2FA (6.7) passa para um login novo. */
data class LoginPrefill(val title: String = "", val username: String = "", val totp: String = "", val password: String = "")

enum class SshMode { Generate, Import }

/** O item salvo. */
data class Saved(
    val vaultId: String,
    val itemId: String,
    /** Em quantos vazamentos a senha nova aparece. */
    val leaks: Long,
    /** O título, se o item tinha sido apagado em outro aparelho e voltou ao salvar. */
    val broughtBack: String?,
)

/**
 * Criar ou editar um item (requisito "Criar, editar e apagar itens"). Editar
 * preserva tudo o que a tela não mostra (outros sites, códigos de
 * recuperação, campos da identidade).
 */
class EditViewModel(
    private val container: AppContainer,
    vaultId: String?,
    private val itemId: String?,
    kind: ItemKind?,
    prefill: LoginPrefill?,
    private val onSaved: (Saved) -> Unit,
) : ViewModel() {
    private val client get() = container.client
    private var original: ItemRecord? = null

    var kind by mutableStateOf(kind ?: ItemKind.LOGIN)
        private set
    val isNew = itemId == null
    var loaded by mutableStateOf(isNew)
        private set
    var vaults by mutableStateOf(emptyList<VaultInfo>())
        private set
    var vaultId by mutableStateOf(vaultId)
    var busy by mutableStateOf(false)
        private set
    var error by mutableStateOf<UiError?>(null)
        private set

    var title by mutableStateOf(prefill?.title.orEmpty())
    var notes by mutableStateOf("")
    var username by mutableStateOf(prefill?.username.orEmpty())
    var password by mutableStateOf(prefill?.password.orEmpty())
    var website by mutableStateOf("")
    var totp by mutableStateOf(prefill?.totp.orEmpty())
    var card by mutableStateOf(CardData("", "", "", "", "", "", "", "", ""))
    var identity by mutableStateOf(IdentityData("", "", "", "", "", "", "", "", "", "", "", "", "", "", "", "", "", "", "", "", "", ""))
    var ssid by mutableStateOf("")
    var wifiSecurity by mutableStateOf(WifiSecurity.WPA_PSK)
    var wifiHidden by mutableStateOf(false)
    var sshMode by mutableStateOf(SshMode.Generate)
    var sshComment by mutableStateOf("")
    var sshPrivate by mutableStateOf("")
    var sshPassphrase by mutableStateOf("")
    var needsPassphrase by mutableStateOf(false)
        private set

    init {
        viewModelScope.launch {
            vaults = runCatching { client.vaults() }.getOrDefault(emptyList()).filter { !it.readOnly }
            if (this@EditViewModel.vaultId == null || vaults.none { it.vaultId == this@EditViewModel.vaultId }) {
                this@EditViewModel.vaultId = vaults.firstOrNull { !it.shared }?.vaultId ?: vaults.firstOrNull()?.vaultId
            }
            if (itemId != null && vaultId != null) load(vaultId, itemId)
        }
    }

    private suspend fun load(vaultId: String, itemId: String) {
        val r = try {
            client.getItem(vaultId, itemId)
        } catch (e: Exception) {
            error = UiError.Thrown(e)
            return
        }
        original = r
        title = r.title
        notes = r.notes
        when (val d = r.data) {
            is ItemData.Login -> {
                kind = ItemKind.LOGIN
                username = d.username
                password = d.password
                website = d.urls.firstOrNull()?.url.orEmpty()
                totp = d.totp.orEmpty()
            }
            is ItemData.Card -> {
                kind = ItemKind.CARD
                card = d.card
            }
            is ItemData.Identity -> {
                kind = ItemKind.IDENTITY
                identity = d.identity
            }
            is ItemData.WifiNetwork -> {
                kind = ItemKind.WIFI_NETWORK
                ssid = d.ssid
                wifiSecurity = d.security
                password = d.password
                wifiHidden = d.hidden
            }
            is ItemData.SshKey -> kind = ItemKind.SSH_KEY
            is ItemData.Passkey -> kind = ItemKind.PASSKEY
            ItemData.SecureNote -> kind = ItemKind.SECURE_NOTE
            ItemData.Document -> kind = ItemKind.DOCUMENT
        }
        loaded = true
    }

    fun generate() {
        password = client.generatePassword(PasswordOptions(20u, lowercase = true, uppercase = true, digits = true, symbols = true, avoidAmbiguous = false))
    }

    /** 0 a 4, com o usuário e o título como contexto. */
    fun strength(): Int = client.passwordStrength(password, listOf(username, title).filter { it.isNotBlank() }).toInt()

    fun save() {
        if (busy) return
        val vault = vaultId ?: return
        if (title.isBlank() && !(kind == ItemKind.SSH_KEY && isNew)) {
            error = UiError.Text(R.string.title_required)
            return
        }
        busy = true
        error = null
        viewModelScope.launch {
            try {
                val wasGone = itemId != null && isGone(vault, itemId)
                val saved = if (kind == ItemKind.SSH_KEY && isNew) newSshKey(vault) else client.saveItem(record(vault))
                val leaks = container.watchtower.checkSaved(original, saved)
                onSaved(Saved(saved.vaultId, saved.id, leaks, saved.title.takeIf { wasGone }))
            } catch (_: InvalidTotp) {
                error = UiError.Text(R.string.scan2fa_invalid)
            } catch (e: FfiException.NeedsPassphrase) {
                needsPassphrase = true
                error = UiError.Thrown(e)
            } catch (e: FfiException.NotFound) {
                // Movido para outro cofre em outro aparelho: a tela fica, com o que foi digitado.
                error = if (isNew) UiError.Thrown(e) else UiError.Text(R.string.edit_gone)
            } catch (e: Exception) {
                error = UiError.Thrown(e)
            } finally {
                busy = false
            }
        }
    }

    private suspend fun isGone(vault: String, item: String): Boolean = try {
        client.getItem(vault, item)
        false
    } catch (_: FfiException.NotFound) {
        true
    }

    private suspend fun newSshKey(vault: String): ItemRecord {
        val t = title.trim().ifEmpty { null }
        return when (sshMode) {
            SshMode.Generate -> client.createSshKey(vault, t, sshComment.trim())
            SshMode.Import -> client.importSshKey(vault, t, sshPrivate, sshPassphrase.ifEmpty { null })
        }
    }

    private fun record(vault: String): ItemRecord {
        val o = original
        val data: ItemData = when (kind) {
            ItemKind.LOGIN -> {
                val old = o?.data as? ItemData.Login
                val secret = totp.trim().ifEmpty { null }
                if (secret != null) {
                    try {
                        client.parseTotp(secret)
                    } catch (_: FfiException) {
                        throw InvalidTotp()
                    }
                }
                val first = website.trim().ifEmpty { null }?.let { url ->
                    old?.urls?.firstOrNull()?.copy(url = url) ?: LoginUrlRecord(url, exactHost = false, allowHttp = false)
                }
                ItemData.Login(username.trim(), password, listOfNotNull(first) + old?.urls.orEmpty().drop(1), secret, old?.recoveryCodes.orEmpty())
            }
            ItemKind.CARD -> ItemData.Card(card)
            ItemKind.IDENTITY -> ItemData.Identity(identity)
            ItemKind.WIFI_NETWORK -> ItemData.WifiNetwork(ssid.trim(), wifiSecurity, password, wifiHidden)
            ItemKind.SECURE_NOTE -> ItemData.SecureNote
            else -> o?.data ?: ItemData.SecureNote
        }
        return o?.copy(title = title.trim(), notes = notes, data = data) ?: ItemRecord(
            vaultId = vault, id = "", title = title.trim(), notes = notes, favorite = false, tags = emptyList(),
            fields = emptyList(), attachments = emptyList(), createdAt = 0, updatedAt = 0,
            conflictResolved = false, pending = false, data = data,
        )
    }

    private class InvalidTotp : Exception("segredo 2FA inválido")
}
