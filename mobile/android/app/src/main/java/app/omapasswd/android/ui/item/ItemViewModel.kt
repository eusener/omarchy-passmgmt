package app.omapasswd.android.ui.item

import app.omapasswd.ffi.ItemIcon
import android.os.ParcelFileDescriptor
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.lifecycle.ViewModel
import androidx.lifecycle.viewModelScope
import app.omapasswd.android.AppContainer
import app.omapasswd.android.R
import app.omapasswd.android.data.AttachmentFiles
import app.omapasswd.android.data.AttachmentTooLargeException
import app.omapasswd.android.data.NoSpaceException
import app.omapasswd.android.data.PickedFile
import app.omapasswd.android.ui.enter.UiError
import app.omapasswd.ffi.AttachmentInfo
import app.omapasswd.ffi.FfiException
import app.omapasswd.ffi.ItemData
import app.omapasswd.ffi.ItemRecord
import app.omapasswd.ffi.TotpCode
import app.omapasswd.ffi.VaultInfo
import java.io.File
import kotlinx.coroutines.launch

/** Avisos do Watchtower que valem para o item (sem consultar vazamentos). */
data class ItemWarnings(val reusedIn: Int = 0, val weak: Boolean = false, val breaches: Long = 0)

class ItemViewModel(
    private val container: AppContainer,
    val vaultId: String,
    val itemId: String,
) : ViewModel() {
    private val client get() = container.client
    private val files = AttachmentFiles(client, container.openDir)

    var item by mutableStateOf<ItemRecord?>(null)
        private set
    var vault by mutableStateOf<VaultInfo?>(null)
        private set
    var totp by mutableStateOf<TotpCode?>(null)
        private set
    var warnings by mutableStateOf(ItemWarnings())
        private set
    var error by mutableStateOf<UiError?>(null)
        private set
    var busy by mutableStateOf(false)
        private set

    /** O mesmo ícone da lista: título, primeiro site e tipo. */
    fun icon(item: ItemRecord): ItemIcon =
        client.itemIcon(kindOf(item.data), item.title, (item.data as? ItemData.Login)?.urls?.firstOrNull()?.url.orEmpty())

    /** O título do item que sumiu deste cofre depois de aberto (apagado ou movido em outro aparelho). */
    var goneTitle by mutableStateOf<String?>(null)
        private set

    /** Apagado por esta tela, que já mostra o "Desfazer". */
    private var deletedHere = false

    /** Mensagem do tamanho do anexo recusado, em bytes. */
    var tooLarge by mutableStateOf<Long?>(null)
        private set

    val readOnly get() = vault?.readOnly ?: true

    init {
        viewModelScope.launch { client.events.itemsVersion.collect { load() } }
    }

    private suspend fun load() {
        try {
            val record = client.getItem(vaultId, itemId)
            item = record
            goneTitle = null
            vault = client.vaults().firstOrNull { it.vaultId == vaultId }
            refreshTotp()
            warnings = warningsFor(record)
        } catch (e: FfiException.NotFound) {
            val open = item
            if (open == null) {
                if (goneTitle == null) error = UiError.Thrown(e)
            } else if (!deletedHere) {
                item = null
                totp = null
                goneTitle = open.title
            }
        } catch (e: Exception) {
            if (item == null) error = UiError.Thrown(e)
        }
    }

    suspend fun refreshTotp() {
        totp = if ((item?.data as? ItemData.Login)?.totp != null) runCatching { client.totp(vaultId, itemId) }.getOrNull() else null
    }

    private suspend fun warningsFor(r: ItemRecord): ItemWarnings {
        if ((r.data as? ItemData.Login)?.password.isNullOrEmpty()) return ItemWarnings()
        val report = runCatching { client.watchtowerReport(container.watchtower.breachCheck) }.getOrNull() ?: return ItemWarnings()
        val mine = { s: app.omapasswd.ffi.ItemSummary -> s.vaultId == vaultId && s.id == itemId }
        val reused = report.reused.firstOrNull { g -> g.items.any(mine) }?.total?.toInt() ?: 0
        val breaches = report.breached.firstOrNull { mine(it.item) }?.count?.toLong() ?: 0
        return ItemWarnings(reusedIn = reused, weak = report.weak.any { mine(it.item) }, breaches = breaches)
    }

    /**
     * Confere de novo se o item sumiu: salvar uma edição pode tê-lo trazido de
     * volta antes de o detalhe voltar a ser a tela da frente.
     */
    suspend fun stillGone(): Boolean {
        load()
        return goneTitle != null
    }

    suspend fun delete() {
        deletedHere = true
        try {
            client.deleteItem(vaultId, itemId)
        } catch (e: Exception) {
            deletedHere = false
            throw e
        }
    }

    suspend fun undoDelete() {
        client.restoreItem(vaultId, itemId)
        deletedHere = false
    }

    fun attach(file: PickedFile) = work {
        tooLarge = null
        try {
            files.add(vaultId, itemId, file)
        } catch (e: AttachmentTooLargeException) {
            tooLarge = e.size
        }
    }

    /** Decifra o anexo para abrir; `null` se não deu (o erro fica em [error]). */
    suspend fun decrypt(att: AttachmentInfo): File? {
        error = null
        return try {
            files.decryptForOpening(vaultId, itemId, att)
        } catch (_: NoSpaceException) {
            error = UiError.Text(R.string.attach_no_space)
            null
        } catch (e: Exception) {
            error = UiError.Thrown(e)
            null
        }
    }

    fun saveTo(att: AttachmentInfo, target: ParcelFileDescriptor, done: () -> Unit) = work {
        files.saveTo(vaultId, itemId, att, target)
        done()
    }

    fun removeAttachment(att: AttachmentInfo) = work { client.removeAttachment(vaultId, itemId, att.id) }

    fun noApp() {
        error = UiError.Text(R.string.attach_no_app)
    }

    private fun work(block: suspend () -> Unit) {
        if (busy) return
        busy = true
        error = null
        viewModelScope.launch {
            try {
                block()
            } catch (e: Exception) {
                error = UiError.Thrown(e)
            } finally {
                busy = false
            }
        }
    }
}
