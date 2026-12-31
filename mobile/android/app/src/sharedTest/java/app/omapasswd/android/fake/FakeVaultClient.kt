package app.omapasswd.android.fake

import app.omapasswd.ffi.ItemIcon
import app.omapasswd.ffi.IconSymbol
import app.omapasswd.ffi.IconHue
import app.omapasswd.android.data.ClientEvents
import app.omapasswd.android.data.VaultClient
import app.omapasswd.ffi.AccountInfo
import app.omapasswd.ffi.AttachmentInfo
import app.omapasswd.ffi.BiometricStatus
import app.omapasswd.ffi.BreachedItem
import app.omapasswd.ffi.DeviceInfo
import app.omapasswd.ffi.EmergencyKit
import app.omapasswd.ffi.EnterOutcome
import app.omapasswd.ffi.EnterRequest
import app.omapasswd.ffi.FfiException
import app.omapasswd.ffi.IntegrityInfo
import app.omapasswd.ffi.ItemData
import app.omapasswd.ffi.ItemKind
import app.omapasswd.ffi.ItemRecord
import app.omapasswd.ffi.ItemRevision
import app.omapasswd.ffi.ItemSummary
import app.omapasswd.ffi.KitInfo
import app.omapasswd.ffi.LockReason
import app.omapasswd.ffi.Member
import app.omapasswd.ffi.PairOffer
import app.omapasswd.ffi.PassphraseOptions
import app.omapasswd.ffi.PasswordOptions
import app.omapasswd.ffi.PendingShare
import app.omapasswd.ffi.QrMatrix
import app.omapasswd.ffi.Permission
import app.omapasswd.ffi.Promotion
import app.omapasswd.ffi.RegisterRequest
import app.omapasswd.ffi.ReusedGroup
import app.omapasswd.ffi.ShareOutcome
import app.omapasswd.ffi.SyncState
import app.omapasswd.ffi.SyncStatus
import app.omapasswd.ffi.TotpCode
import app.omapasswd.ffi.TotpInfo
import app.omapasswd.ffi.TrashedItem
import app.omapasswd.ffi.VaultInfo
import app.omapasswd.ffi.VaultIntegrity
import app.omapasswd.ffi.VaultMembers
import app.omapasswd.ffi.WatchtowerReport
import app.omapasswd.ffi.WeakItem
import java.security.SecureRandom
import java.time.Clock
import java.util.UUID

/**
 * O `Client` do FFI em memória, para os testes de ViewModel e de tela (D15).
 * Sem servidor nem rede: o "servidor" é [server], e o relógio é injetável.
 * Os erros são os mesmos `FfiException` do FFI real.
 */
class FakeVaultClient(var clock: Clock = Clock.systemUTC()) : VaultClient {
    override val events = ClientEvents()

    /** A conta como o servidor a conhece. */
    data class Server(
        val url: String = "https://cofre.exemplo",
        val email: String = "ana@exemplo.com",
        val password: String = "senha mestra certa",
        val secretKey: String = "OP1-AAAAA-BBBBB-CCCCC-DDDDD-EEEEE-FFF",
        val fingerprint: String = "SHA256:fake-fingerprint",
        val accountId: String = "conta-1",
        val invite: String = "convite-1",
        /** O texto do QR de pareamento que o desktop mostra. */
        val pairQr: String = "omapasswd-pair:1:fake",
    )

    var server = Server()

    /** Sem rede: o sync fica offline e as chamadas de rede falham. */
    var offline = false

    /** O Keystore perdeu a chave: o `device.json` ficou ilegível. */
    var deviceUnreadable = false

    /** Contagem de vazamentos por senha, para o Watchtower. */
    val breaches = mutableMapOf<String, Long>()

    /** Outras contas do servidor e suas impressões digitais, para compartilhar. */
    val users = mutableMapOf("bruno@exemplo.com" to "SHA256:bruno")

    /** Os "descritores de arquivo" dos anexos: o teste abre um com [openFd]. */
    val files = mutableMapOf<Int, ByteArray>()

    /** O QR de pareamento expirou (mais de 5 minutos) ou já foi usado. */
    var pairExpired = false

    /** O relógio do aparelho difere do servidor no último sync. */
    var clockWarning = false

    /** O `core` conta 14 dias sem a senha mestra. */
    var passwordExpired = false

    /** Quantas vezes o app mandou credenciais ao servidor (entrar ou cadastrar). */
    var credentialsSent = 0
        private set

    /** A frase das chaves SSH cifradas aceitas por [importSshKey]. */
    var sshPassphrase = "frase ssh"

    /** Contas cuja chave pública mudou desde a conferência: convidar para com `KeyChanged`. */
    val keyChanged = mutableSetOf<String>()

    /** O que a Integridade mostra; `null` usa um código fixo por cofre. */
    var integrityInfo: IntegrityInfo? = null

    /** O sorteio do gerador; as capturas de tela usam um com semente fixa. */
    var random: java.util.Random = SecureRandom()

    /** A última verificação completa de vazamentos tem mais de 7 dias. */
    var checkDue = false

    /** Quantas verificações completas rodaram. */
    var checks = 0

    /** Dispositivos revogados por `revokeDevice`. */
    val revokedDevices = mutableListOf<String>()

    private var account: AccountInfo? = null
    private var pending: AccountInfo? = null
    private var pendingPaired: PairOffer? = null
    private var unlocked = false
    private var failures = 0
    private var lastFailureAt = 0L
    private var kek: ByteArray? = null
    private var lastSyncAt: Long? = null

    private val vaults = linkedMapOf<String, VaultInfo>()
    private val items = linkedMapOf<Pair<String, String>, ItemRecord>()
    private val deleted = linkedMapOf<Pair<String, String>, Long>()
    private val history = mutableMapOf<Pair<String, String>, MutableList<ItemRevision>>()
    private val members = mutableMapOf<String, MutableList<Member>>()
    private val shares = mutableListOf<PendingShare>()
    private val promotions = mutableListOf<Promotion>()
    private val ignored = mutableSetOf<Pair<String, String>>()
    private val devices = mutableListOf<DeviceInfo>()
    private var nextFd = 100

    private fun now() = clock.millis()

    // ---------------------------------------------------------------- testes

    /** O desktop revogou este celular, e o sync percebeu. */
    fun revokeThisPhone() {
        account = account?.copy(revoked = true)
        unlocked = false
        events.onState(SyncState(SyncStatus.REVOKED, lastSyncAt, "aparelho revogado"))
    }

    /** Começa com a conta já neste aparelho, travada, e um cofre "Pessoal". */
    fun seedAccount(): AccountInfo {
        val acc = AccountInfo(server.accountId, server.email, server.url, "celular-1", false)
        account = acc
        devices.clear()
        devices += DeviceInfo("desktop-1", "Desktop", "desktop", now() - 86_400_000, now(), false)
        devices += DeviceInfo(acc.deviceId, "Celular", "mobile", now(), now(), true)
        if (vaults.isEmpty()) addVault("Pessoal")
        return acc
    }

    fun addVault(name: String, shared: Boolean = false, readOnly: Boolean = false): String {
        val id = "cofre-${vaults.size + 1}"
        vaults[id] = VaultInfo(id, name, shared, if (shared) (if (readOnly) "read" else "write") else null, readOnly, 0u)
        members[id] = if (readOnly) {
            mutableListOf(
                Member("conta-dona", "carla@empresa.exemplo", Permission.MANAGE, you = false, creator = true),
                Member(server.accountId, server.email, Permission.READ, you = true, creator = false),
            )
        } else {
            mutableListOf(Member(server.accountId, server.email, Permission.MANAGE, you = true, creator = true))
        }
        return id
    }

    /** Alguém que já aceitou o convite para o cofre. */
    fun addMember(vaultId: String, email: String, permission: Permission) {
        members.getValue(vaultId) += Member("conta-" + email.substringBefore('@'), email, permission, you = false, creator = false)
    }

    /** Os membros de um cofre, como o servidor os tem. */
    fun membersOf(vaultId: String): List<Member> = members.getValue(vaultId).toList()

    /** O id do cofre com este nome. */
    fun vaultId(name: String): String = vaults.values.first { it.name == name }.vaultId

    /** Todos os itens guardados, apagados ou não. */
    fun allItems(): List<ItemRecord> = items.values.toList()

    /** Guarda um item direto, sem passar pela trava. */
    fun put(item: ItemRecord): ItemRecord {
        val id = item.id.ifEmpty { UUID.randomUUID().toString() }
        val stored = item.copy(id = id, createdAt = item.createdAt.takeIf { it > 0 } ?: now(), updatedAt = now())
        items[stored.vaultId to id] = stored
        return stored
    }

    fun login(vaultId: String, title: String, username: String, password: String, totp: String? = null, url: String? = null) = put(
        blank(vaultId, title, ItemData.Login(username, password, listOfNotNull(url).map { app.omapasswd.ffi.LoginUrlRecord(it, false, false) }, totp, emptyList())),
    )

    /** Outro aparelho apagou o item, e o sync trouxe a exclusão. */
    fun deleteElsewhere(vaultId: String, itemId: String) {
        deleted[vaultId to itemId] = now()
        events.onItemsChanged()
    }

    /** Outro aparelho moveu o item para outro cofre. */
    fun moveElsewhere(vaultId: String, itemId: String, to: String) {
        val item = items.remove(vaultId to itemId)!!
        items[to to itemId] = item.copy(vaultId = to)
        events.onItemsChanged()
    }

    /** O desbloqueio com a KEK espera até o teste completar. */
    var holdUnlock: kotlinx.coroutines.CompletableDeferred<Unit>? = null

    /** A próxima leitura de um item falha com este erro. */
    var getError: FfiException? = null

    fun openFd(bytes: ByteArray): Int = nextFd++.also { files[it] = bytes }

    /** Uma pendência de compartilhamento chegando de outra conta. */
    fun incomingShare(vaultName: String, from: String, fingerprint: String): String {
        val id = addVault(vaultName, shared = true)
        shares += PendingShare(id, from, fingerprint, keyChanged = false)
        return id
    }

    fun kitQr(): String = "$KIT_PREFIX${server.url}|${server.email}|${server.secretKey}"

    /** O que o laço de sync faria quando a senha muda em outro aparelho. */
    fun lockFromElsewhere() {
        unlocked = false
        events.onState(SyncState(SyncStatus.LOCKED, lastSyncAt, null))
        events.onLocked(LockReason.UNLOCK_CHANGED)
    }

    // ---------------------------------------------------------------- entrar

    override fun account(): AccountInfo? {
        if (account != null && deviceUnreadable) throw FfiException.DeviceUnreadable()
        return account
    }

    override suspend fun probeServer(serverUrl: String): String {
        if (offline || serverUrl != server.url) throw FfiException.Unavailable("sem resposta de $serverUrl")
        return server.fingerprint
    }

    override fun readKitQr(text: String): KitInfo {
        val t = text.trim()
        val parts = t.removePrefix(KIT_PREFIX).split('|')
        if (!t.startsWith(KIT_PREFIX) || parts.size != 3) throw FfiException.Invalid("não é o QR do Emergency Kit")
        return KitInfo(parts[0], parts[1], parts[2])
    }

    override suspend fun pairJoin(qr: String): PairOffer {
        if (offline) throw FfiException.Unavailable("sem rede")
        if (!qr.trim().startsWith(PAIR_PREFIX)) throw FfiException.Invalid("não é um QR de pareamento")
        if (pairExpired || qr.trim() != server.pairQr) throw FfiException.NotFound("QR expirado ou já usado")
        return PairOffer(server.url, server.email, server.fingerprint).also { pendingPaired = it }
    }

    override suspend fun enterPaired(password: String, deviceName: String): EnterOutcome {
        pendingPaired ?: throw FfiException.NotFound("leia o QR de novo")
        credentialsSent++
        if (password != server.password) throw FfiException.BadCredentials()
        pendingPaired = null
        return arrive(deviceName)
    }

    override suspend fun enter(req: EnterRequest): EnterOutcome {
        if (offline || req.serverUrl != server.url) throw FfiException.Unavailable("sem resposta de ${req.serverUrl}")
        if (req.fingerprint == null) throw FfiException.NeedsConfirmation(server.fingerprint)
        if (req.fingerprint != server.fingerprint) throw FfiException.FingerprintMismatch()
        if (!normalizeKey(req.secretKey).startsWith("OP1")) throw FfiException.SecretKeyFormat()
        credentialsSent++
        if (req.email != server.email || normalizeKey(req.secretKey) != normalizeKey(server.secretKey) || req.password != server.password) {
            throw FfiException.BadCredentials()
        }
        return arrive(req.deviceName)
    }

    override suspend fun register(req: RegisterRequest): EnterOutcome {
        if (offline || req.serverUrl != server.url) throw FfiException.Unavailable("sem resposta de ${req.serverUrl}")
        if (req.fingerprint == null) throw FfiException.NeedsConfirmation(server.fingerprint)
        if (req.fingerprint != server.fingerprint) throw FfiException.FingerprintMismatch()
        credentialsSent++
        if (req.invite != server.invite) throw FfiException.InviteRejected()
        if (req.password.length < 8) throw FfiException.WeakKdf("senha curta demais")
        server = server.copy(email = req.email, password = req.password)
        return arrive(req.deviceName)
    }

    private fun arrive(deviceName: String): EnterOutcome {
        val acc = AccountInfo(server.accountId, server.email, server.url, "celular-${UUID.randomUUID()}", false)
        val current = account
        if (current != null && !deviceUnreadable && current.accountId != acc.accountId) {
            pending = acc
            return EnterOutcome.ReplaceOther(current.email)
        }
        if (current != null && deviceUnreadable && current.accountId != acc.accountId) {
            pending = acc
            return EnterOutcome.ReplaceOther(null)
        }
        return settle(acc, deviceName)
    }

    private fun settle(acc: AccountInfo, deviceName: String = "Celular"): EnterOutcome {
        val reused = account?.accountId == acc.accountId
        val removed = account?.takeIf { it.accountId != acc.accountId }?.let { listOf(it.accountId) } ?: emptyList()
        if (removed.isNotEmpty()) clearVault()
        account = acc
        deviceUnreadable = false
        devices.removeAll { it.current }
        devices += DeviceInfo(acc.deviceId, deviceName, "mobile", now(), now(), true)
        if (vaults.isEmpty()) addVault("Pessoal")
        open()
        return EnterOutcome.Done(acc, reused, removed)
    }

    override suspend fun finishEnter(replaceOther: Boolean): EnterOutcome {
        val acc = pending ?: throw FfiException.NotFound("nenhuma entrada em andamento")
        pending = null
        if (!replaceOther) throw FfiException.Invalid("entrada cancelada")
        return settle(acc)
    }

    // ---------------------------------------------------------------- destravar

    override fun unlockWaitMs(): ULong {
        device()
        if (failures < 3) return 0uL
        val delay = minOf(1L shl minOf(failures - 3, 5), 30L) * 1000
        val elapsed = now() - lastFailureAt
        return if (elapsed < 0) delay.toULong() else maxOf(delay - elapsed, 0).toULong()
    }

    override suspend fun unlock(password: String): AccountInfo {
        val acc = device()
        val wait = unlockWaitMs()
        if (wait > 0uL) throw FfiException.TooSoon(wait)
        if (password != server.password) {
            failures += 1
            lastFailureAt = now()
            throw FfiException.BadCredentials()
        }
        failures = 0
        open()
        return acc
    }

    override suspend fun unlockWithKek(kek: ByteArray): AccountInfo {
        val acc = device()
        holdUnlock?.await()
        val stored = this.kek ?: throw FfiException.PasswordRequired("biometria desligada")
        if (!stored.contentEquals(kek)) throw FfiException.BadCredentials()
        open()
        return acc
    }

    private fun open() {
        unlocked = true
        lastSyncAt = if (offline) lastSyncAt else now()
        events.onState(SyncState(if (offline) SyncStatus.OFFLINE else SyncStatus.IDLE, lastSyncAt, null))
    }

    override fun biometricStatus(): BiometricStatus = BiometricStatus(kek != null, passwordExpired)

    override suspend fun enableBiometric(password: String): ByteArray {
        requireUnlocked()
        if (password != server.password) throw FfiException.BadCredentials()
        return ByteArray(32).also { SecureRandom().nextBytes(it); kek = it.copyOf() }
    }

    override fun disableBiometric() {
        kek = null
    }

    override suspend fun isUnlocked(): Boolean = unlocked

    override suspend fun lock() {
        unlocked = false
        events.onState(SyncState(SyncStatus.LOCKED, lastSyncAt, null))
    }

    override suspend fun signOut() {
        lock()
        account = null
        kek = null
        failures = 0
        deviceUnreadable = false
        clearVault()
    }

    private fun clearVault() {
        vaults.clear(); items.clear(); deleted.clear(); history.clear(); members.clear()
        shares.clear(); promotions.clear(); ignored.clear()
    }

    private fun device(): AccountInfo {
        val acc = account ?: throw FfiException.NoAccount()
        if (deviceUnreadable) throw FfiException.DeviceUnreadable()
        return acc
    }

    private fun requireUnlocked() {
        device()
        if (!unlocked) throw FfiException.Locked()
    }

    // ---------------------------------------------------------------- itens

    override suspend fun vaults(): List<VaultInfo> {
        requireUnlocked()
        return vaults.values.map { v -> v.copy(itemCount = live().count { it.vaultId == v.vaultId }.toULong()) }
    }

    private fun live() = items.filterKeys { it !in deleted }.values

    override suspend fun listItems(vaultId: String?, query: String, kinds: List<ItemKind>): List<ItemSummary> {
        requireUnlocked()
        val q = query.trim().lowercase()
        return live()
            .filter { vaultId == null || it.vaultId == vaultId }
            .map { summary(it) }
            .filter { kinds.isEmpty() || it.kind in kinds }
            .filter { q.isEmpty() || it.title.lowercase().contains(q) || it.detail.lowercase().contains(q) }
            .sortedWith(compareByDescending<ItemSummary> { it.favorite }.thenBy { it.title.lowercase() })
    }

    override suspend fun getItem(vaultId: String, itemId: String): ItemRecord {
        requireUnlocked()
        getError?.let { getError = null; throw it }
        return items[vaultId to itemId]?.takeIf { (vaultId to itemId) !in deleted } ?: throw FfiException.NotFound(itemId)
    }

    override suspend fun field(vaultId: String, itemId: String, field: String): String {
        val item = getItem(vaultId, itemId)
        val value = when (val d = item.data) {
            is ItemData.Login -> when (field) {
                "username" -> d.username
                "password" -> d.password
                "totp" -> d.totp?.let { TotpSpec.parse(it).code(now()) }
                else -> null
            }
            is ItemData.Card -> when (field) {
                "number" -> d.card.number
                "cvv" -> d.card.cvv
                "pin" -> d.card.pin
                "holder" -> d.card.holder
                "expiry" -> d.card.expiry
                else -> null
            }
            is ItemData.WifiNetwork -> if (field == "password") d.password else null
            is ItemData.SshKey -> when (field) {
                "public_key" -> d.publicKey
                "private_key" -> d.privateKey
                else -> null
            }
            else -> null
        }
        return value
            ?: if (field == "notes") item.notes else null
            ?: item.fields.firstOrNull { it.id == field || it.label == field }?.value
            ?: throw FfiException.NotFound(field)
    }

    override suspend fun totp(vaultId: String, itemId: String): TotpCode {
        val item = getItem(vaultId, itemId)
        val secret = (item.data as? ItemData.Login)?.totp ?: throw FfiException.NotFound("totp")
        val spec = TotpSpec.parse(secret)
        val period = spec.info.periodSecs.toLong()
        val elapsed = (now() / 1000) % period
        return TotpCode(spec.code(now()), period.toULong(), (period - elapsed).toULong(), clockWarning)
    }

    override suspend fun saveItem(item: ItemRecord): ItemRecord {
        requireUnlocked()
        val vault = vaults[item.vaultId] ?: throw FfiException.NotFound(item.vaultId)
        if (vault.readOnly) throw FfiException.ReadOnly(vault.name)
        if (item.data is ItemData.Passkey || item.data is ItemData.Document) {
            if (item.id.isEmpty()) throw FfiException.Invalid("este tipo não é criado no celular")
        }
        val key = item.vaultId to item.id
        val previous = items[key]
        if (item.id.isNotEmpty() && previous == null) throw FfiException.NotFound(item.id)
        // Salvar um item da Lixeira o traz de volta, como no `core`.
        deleted.remove(key)
        if (previous != null) archive(key, previous, conflict = false)
        val saved = put(item.copy(pending = offline, createdAt = previous?.createdAt ?: 0))
        changed()
        return saved
    }

    private fun archive(key: Pair<String, String>, old: ItemRecord, conflict: Boolean) {
        val revs = history.getOrPut(key) { mutableListOf() }
        revs.add(0, ItemRevision((revs.size + 1).toULong(), now(), conflict, old))
    }

    override suspend fun deleteItem(vaultId: String, itemId: String) {
        getItem(vaultId, itemId)
        if (vaults[vaultId]?.readOnly == true) throw FfiException.ReadOnly(vaultId)
        deleted[vaultId to itemId] = now()
        changed()
    }

    override suspend fun restoreItem(vaultId: String, itemId: String) {
        requireUnlocked()
        deleted.remove(vaultId to itemId) ?: throw FfiException.NotFound(itemId)
        changed()
    }

    override suspend fun trash(): List<TrashedItem> {
        requireUnlocked()
        return deleted.mapNotNull { (key, at) -> items[key]?.let { TrashedItem(summary(it), at) } }
            .sortedByDescending { it.deletedAt }
    }

    override suspend fun itemHistory(vaultId: String, itemId: String): List<ItemRevision> {
        getItem(vaultId, itemId)
        return history[vaultId to itemId].orEmpty().toList()
    }

    override suspend fun restoreRevision(vaultId: String, itemId: String, rev: ULong) {
        val current = getItem(vaultId, itemId)
        val old = history[vaultId to itemId].orEmpty().firstOrNull { it.rev == rev } ?: throw FfiException.NotFound("rev $rev")
        saveItem(old.item.copy(id = current.id, vaultId = vaultId, attachments = current.attachments))
    }

    override suspend fun addAttachment(vaultId: String, itemId: String, fileName: String, fd: Int): AttachmentInfo {
        val item = getItem(vaultId, itemId)
        val bytes = files.remove(fd) ?: throw FfiException.Invalid("descritor $fd")
        val info = AttachmentInfo(UUID.randomUUID().toString(), fileName, mime(fileName), bytes.size.toULong())
        attachments[info.id] = bytes
        saveItem(item.copy(attachments = item.attachments + info))
        return info
    }

    private val attachments = mutableMapOf<String, ByteArray>()

    override suspend fun saveAttachment(vaultId: String, itemId: String, attachmentId: String, fd: Int) {
        val item = getItem(vaultId, itemId)
        if (item.attachments.none { it.id == attachmentId }) throw FfiException.NotFound(attachmentId)
        if (offline && attachmentId !in attachments) throw FfiException.Unavailable("anexo não baixado")
        files[fd] = attachments[attachmentId] ?: throw FfiException.NotFound(attachmentId)
    }

    override suspend fun removeAttachment(vaultId: String, itemId: String, attachmentId: String) {
        val item = getItem(vaultId, itemId)
        if (item.attachments.none { it.id == attachmentId }) throw FfiException.NotFound(attachmentId)
        attachments.remove(attachmentId)
        saveItem(item.copy(attachments = item.attachments.filterNot { it.id == attachmentId }))
    }

    override suspend fun createSshKey(vaultId: String, title: String?, comment: String): ItemRecord {
        requireUnlocked()
        val tag = UUID.randomUUID().toString().take(8)
        val data = ItemData.SshKey(
            privateKey = "-----BEGIN OPENSSH PRIVATE KEY-----\nfake-$tag\n-----END OPENSSH PRIVATE KEY-----\n",
            publicKey = "ssh-ed25519 AAAAfake$tag $comment",
            fingerprint = "SHA256:$tag",
        )
        return saveItem(blank(vaultId, title ?: comment.ifEmpty { "Chave SSH" }, data))
    }

    override suspend fun importSshKey(vaultId: String, title: String?, text: String, passphrase: String?): ItemRecord {
        requireUnlocked()
        if (!text.contains("PRIVATE KEY")) throw FfiException.Invalid("não é uma chave privada")
        if (text.contains("ENCRYPTED")) {
            if (passphrase == null) throw FfiException.NeedsPassphrase("a chave tem frase")
            if (passphrase != sshPassphrase) throw FfiException.WrongPassphrase("frase errada")
        }
        val data = ItemData.SshKey(text, "ssh-ed25519 AAAAimported", "SHA256:imported")
        return saveItem(blank(vaultId, title ?: "Chave SSH", data))
    }

    private fun changed() {
        events.onItemsChanged()
    }

    // ---------------------------------------------------------------- sync

    override suspend fun syncNow(): SyncState {
        requireUnlocked()
        val state = if (offline) {
            SyncState(SyncStatus.OFFLINE, lastSyncAt, "sem rede")
        } else {
            items.replaceAll { _, v -> v.copy(pending = false) }
            lastSyncAt = now()
            SyncState(SyncStatus.IDLE, lastSyncAt, null)
        }
        events.onState(state)
        return state
    }

    override suspend fun syncState(): SyncState = events.state.value

    // ---------------------------------------------------------------- Watchtower

    override suspend fun watchtowerReport(breachCheck: Boolean): WatchtowerReport {
        requireUnlocked()
        val logins = live().filter { it.data is ItemData.Login && (it.vaultId to it.id) !in ignored }
        val pw = { r: ItemRecord -> (r.data as ItemData.Login).password }
        val withPassword = logins.filter { pw(it).isNotEmpty() }
        return WatchtowerReport(
            breachCheck = breachCheck,
            breached = if (breachCheck) withPassword.mapNotNull { r -> breaches[pw(r)]?.let { BreachedItem(summary(r), it.toULong()) } } else emptyList(),
            reused = withPassword.groupBy(pw).values.filter { it.size > 1 }.map { g -> ReusedGroup(g.size.toULong(), g.map(::summary)) },
            weak = withPassword.mapNotNull { r -> passwordStrength(pw(r), emptyList()).takeIf { it < 3u }?.let { WeakItem(summary(r), it) } },
            no2fa = emptyList(),
            ignored = live().filter { (it.vaultId to it.id) in ignored }.map(::summary),
            unchecked = 0uL,
            lastCheck = if (breachCheck) now() else null,
            checkDue = breachCheck && checkDue,
            error = null,
        )
    }

    override suspend fun watchtowerCheck(force: Boolean): WatchtowerReport {
        checks++
        checkDue = false
        if (offline) {
            return watchtowerReport(false).copy(error = "sem rede")
        }
        return watchtowerReport(true)
    }

    override suspend fun checkPassword(password: String): ULong {
        if (offline) throw FfiException.Unavailable("sem rede")
        return (breaches[password] ?: 0L).toULong()
    }

    override suspend fun watchtowerIgnore(vaultId: String, itemId: String, ignored: Boolean) {
        getItem(vaultId, itemId)
        if (ignored) this.ignored += vaultId to itemId else this.ignored -= vaultId to itemId
    }

    // ---------------------------------------------------------------- compartilhar

    override suspend fun createVault(name: String): String {
        requireUnlocked()
        if (name.isBlank()) throw FfiException.Invalid("nome vazio")
        return addVault(name.trim())
    }

    override suspend fun renameVault(vaultId: String, name: String) {
        requireUnlocked()
        val v = vaults[vaultId] ?: throw FfiException.NotFound(vaultId)
        if (v.readOnly) throw FfiException.ReadOnly(v.name)
        vaults[vaultId] = v.copy(name = name.trim())
    }

    override suspend fun vaultMembers(vaultId: String): VaultMembers {
        requireUnlocked()
        val list = members[vaultId] ?: throw FfiException.NotFound(vaultId)
        val me = list.firstOrNull { it.you }
        return VaultMembers(vaultId, list.toList(), me?.permission == Permission.MANAGE, promotions.filter { it.vaultId == vaultId })
    }

    override suspend fun shareVault(vaultId: String, email: String, permission: Permission, fingerprint: String?): ShareOutcome {
        requireUnlocked()
        if (offline) throw FfiException.Unavailable("sem rede")
        val list = members[vaultId] ?: throw FfiException.NotFound(vaultId)
        val known = users[email] ?: throw FfiException.NotFound(email)
        if (email in keyChanged) throw FfiException.KeyChanged("a chave de $email mudou desde que você a conferiu")
        if (fingerprint == null) return ShareOutcome.NeedsConfirmation(email, known)
        if (fingerprint != known) throw FfiException.FingerprintMismatch()
        list.removeAll { it.email == email }
        list += Member("conta-$email", email, permission, you = false, creator = false)
        vaults[vaultId] = vaults.getValue(vaultId).copy(shared = true)
        return ShareOutcome.Shared(email, permission)
    }

    override suspend fun setMemberPermission(vaultId: String, accountId: String, permission: Permission) {
        val list = members[vaultId] ?: throw FfiException.NotFound(vaultId)
        val i = list.indexOfFirst { it.accountId == accountId }
        if (i < 0) throw FfiException.NotFound(accountId)
        list[i] = list[i].copy(permission = permission)
    }

    override suspend fun removeMember(vaultId: String, accountId: String) {
        val list = members[vaultId] ?: throw FfiException.NotFound(vaultId)
        if (!list.removeAll { it.accountId == accountId }) throw FfiException.NotFound(accountId)
    }

    override suspend fun pendingShares(): List<PendingShare> {
        requireUnlocked()
        return shares.toList()
    }

    override suspend fun acceptShare(vaultId: String, fingerprint: String): ULong {
        requireUnlocked()
        val share = shares.firstOrNull { it.vaultId == vaultId } ?: throw FfiException.NotFound(vaultId)
        if (share.fingerprint != fingerprint) throw FfiException.FingerprintMismatch()
        shares.remove(share)
        changed()
        return live().count { it.vaultId == vaultId }.toULong()
    }

    override suspend fun ownFingerprint(): String {
        requireUnlocked()
        return "SHA256:${server.accountId}"
    }

    override suspend fun promotions(): List<Promotion> {
        requireUnlocked()
        return promotions.toList()
    }

    override suspend fun dismissPromotion(vaultId: String, seq: ULong) {
        promotions.removeAll { it.vaultId == vaultId && it.seq == seq }
    }

    // ---------------------------------------------------------------- dispositivos e conta

    override suspend fun devices(): List<DeviceInfo> {
        requireUnlocked()
        return devices.toList()
    }

    override suspend fun revokeDevice(deviceId: String, lostOrStolen: Boolean): Boolean {
        requireUnlocked()
        val d = devices.firstOrNull { it.deviceId == deviceId } ?: throw FfiException.NotFound(deviceId)
        if (d.current) throw FfiException.Invalid("este aparelho")
        devices.remove(d)
        revokedDevices += deviceId
        return lostOrStolen
    }

    override suspend fun emergencyKit(password: String): EmergencyKit {
        val acc = device()
        requireUnlocked()
        if (password != server.password) throw FfiException.BadCredentials()
        return EmergencyKit(acc.accountId, acc.email, acc.serverUrl, server.secretKey, server.fingerprint, kitQr())
    }

    override suspend fun integrity(): IntegrityInfo {
        requireUnlocked()
        integrityInfo?.let { return it }
        return IntegrityInfo(
            singleDevice = devices.size <= 1,
            vaults = vaults.values.map { VaultIntegrity(it.vaultId, it.name, "1234 5678", null, needsComparison = false, fork = null, frozen = false) },
        )
    }

    override suspend fun pendingChanges(): ULong {
        requireUnlocked()
        return live().count { it.pending }.toULong() + deleted.keys.count { items[it]?.pending == true }.toULong()
    }

    // ---------------------------------------------------------------- funções soltas

    /** Um desenho fixo: o QR de verdade vem do `core`, testado no Rust. */
    override fun qrMatrix(text: String): QrMatrix {
        val n = 21
        return QrMatrix(n.toUInt(), ByteArray(n * n) { i -> if ((i / n + i % n + text.length) % 3 == 0) 1 else 0 })
    }

    override fun generatePassword(options: PasswordOptions): String {
        val sets = buildList {
            if (options.lowercase) add("abcdefghijkmnopqrstuvwxyz" + if (options.avoidAmbiguous) "" else "l")
            if (options.uppercase) add("ABCDEFGHJKLMNPQRSTUVWXYZ" + if (options.avoidAmbiguous) "" else "IO")
            if (options.digits) add("23456789" + if (options.avoidAmbiguous) "" else "01")
            if (options.symbols) add("!@#$%&*-_=+?")
        }
        if (sets.isEmpty() || options.length < sets.size.toUInt()) throw FfiException.Invalid("opções do gerador")
        val rnd = random
        val chars = sets.map { it[rnd.nextInt(it.length)] }.toMutableList()
        val all = sets.joinToString("")
        while (chars.size < options.length.toInt()) chars += all[rnd.nextInt(all.length)]
        chars.shuffle(rnd)
        return chars.joinToString("")
    }

    override fun generatePassphrase(options: PassphraseOptions): String {
        if (options.words < 3u) throw FfiException.Invalid("poucas palavras")
        val rnd = random
        val words = List(options.words.toInt()) { WORDS[rnd.nextInt(WORDS.size)] }
            .map { if (options.capitalize) it.replaceFirstChar(Char::uppercase) else it }
            .toMutableList()
        if (options.includeDigit) words[rnd.nextInt(words.size)] += rnd.nextInt(10).toString()
        return words.joinToString(options.separator)
    }

    override fun parseTotp(text: String): TotpInfo = TotpSpec.parse(text).info

    /** Um resumo das regras do `core`, que têm os próprios testes: só as palavras usadas aqui. */
    override fun itemIcon(kind: ItemKind, title: String, site: String): ItemIcon {
        val byKind = when (kind) {
            ItemKind.LOGIN, ItemKind.PASSKEY -> ItemIcon(IconSymbol.KEY_ROUND, IconHue.NEUTRAL)
            ItemKind.SECURE_NOTE, ItemKind.DOCUMENT -> ItemIcon(IconSymbol.FILE_TEXT, IconHue.NEUTRAL)
            ItemKind.SSH_KEY -> ItemIcon(IconSymbol.TERMINAL, IconHue.NEUTRAL)
            ItemKind.CARD -> return ItemIcon(IconSymbol.CREDIT_CARD, IconHue.GREEN)
            ItemKind.IDENTITY -> return ItemIcon(IconSymbol.ID_CARD, IconHue.BLUE)
            ItemKind.WIFI_NETWORK -> return ItemIcon(IconSymbol.WIFI, IconHue.CYAN)
        }
        val words = { text: String -> text.lowercase().split(Regex("[^\\p{L}0-9-]+")) }
        return (words(title) + words(site)).firstNotNullOfOrNull { ICONS[it] } ?: byKind
    }

    override fun totpCode(text: String): TotpCode {
        val spec = TotpSpec.parse(text)
        val period = spec.info.periodSecs.toLong()
        return TotpCode(spec.code(now()), period.toULong(), (period - (now() / 1000) % period).toULong(), clockWarning = false)
    }

    override fun passwordStrength(password: String, context: List<String>): UByte {
        if (context.any { it.isNotEmpty() && password.contains(it, ignoreCase = true) }) return 0u
        val classes = listOf(Char::isLowerCase, Char::isUpperCase, Char::isDigit) .count { f -> password.any(f) } +
            if (password.any { !it.isLetterOrDigit() }) 1 else 0
        val score = when {
            password.length < 8 -> 0
            password.length < 10 -> 1
            password.length < 14 -> if (classes >= 3) 3 else 2
            else -> if (classes >= 3 || password.length >= 20) 4 else 3
        }
        return score.toUByte()
    }

    // ---------------------------------------------------------------- apoio

    private fun summary(r: ItemRecord): ItemSummary {
        val (kind, detail, main) = when (val d = r.data) {
            is ItemData.Login -> Triple(ItemKind.LOGIN, d.username, "password".takeIf { d.password.isNotEmpty() })
            is ItemData.SecureNote -> Triple(ItemKind.SECURE_NOTE, r.notes.lineSequence().firstOrNull().orEmpty(), null)
            is ItemData.Card -> Triple(ItemKind.CARD, d.card.number.takeLast(4).let { if (it.isEmpty()) "" else "•••• $it" }, "number")
            is ItemData.Identity -> Triple(ItemKind.IDENTITY, d.identity.fullName, null)
            is ItemData.Document -> Triple(ItemKind.DOCUMENT, r.attachments.firstOrNull()?.fileName.orEmpty(), null)
            is ItemData.SshKey -> Triple(ItemKind.SSH_KEY, d.fingerprint, "public_key")
            is ItemData.WifiNetwork -> Triple(ItemKind.WIFI_NETWORK, d.ssid, "password")
            is ItemData.Passkey -> Triple(ItemKind.PASSKEY, d.userName, null)
        }
        val hasTotp = (r.data as? ItemData.Login)?.totp != null
        return ItemSummary(r.vaultId, r.id, kind, r.title, detail, r.favorite, hasTotp, main, r.pending, r.updatedAt, itemIcon(kind, r.title, (r.data as? ItemData.Login)?.urls?.firstOrNull()?.url.orEmpty()))
    }

    private fun mime(name: String) = when (name.substringAfterLast('.', "").lowercase()) {
        "pdf" -> "application/pdf"
        "png" -> "image/png"
        "jpg", "jpeg" -> "image/jpeg"
        "txt" -> "text/plain"
        else -> "application/octet-stream"
    }

    private fun normalizeKey(k: String) = k.uppercase().filterNot { it == '-' || it.isWhitespace() }

    companion object {
        private val ICONS = mapOf(
            "banco" to ItemIcon(IconSymbol.LANDMARK, IconHue.GREEN),
            "github" to ItemIcon(IconSymbol.CODE, IconHue.PURPLE),
            "e-mail" to ItemIcon(IconSymbol.MAIL, IconHue.RED),
            "loja" to ItemIcon(IconSymbol.SHOPPING_BAG, IconHue.YELLOW),
            "netflix" to ItemIcon(IconSymbol.PLAY, IconHue.RED),
            "streaming" to ItemIcon(IconSymbol.PLAY, IconHue.RED),
            "viagem" to ItemIcon(IconSymbol.PLANE, IconHue.CYAN),
            "escola" to ItemIcon(IconSymbol.GRADUATION_CAP, IconHue.BLUE),
        )
        const val KIT_PREFIX = "omapasswd-kit:1:"
        const val PAIR_PREFIX = "omapasswd-pair:1:"
        private val WORDS = listOf("abacate", "bicicleta", "caderno", "dado", "elefante", "farol", "girassol", "horta", "ilha", "janela", "kiwi", "lanterna", "montanha", "navio", "orvalho", "pipoca")

        /** Um item vazio do tipo dado, para criar. */
        fun blank(vaultId: String, title: String, data: ItemData) = ItemRecord(
            vaultId = vaultId, id = "", title = title, notes = "", favorite = false, tags = emptyList(),
            fields = emptyList(), attachments = emptyList(), createdAt = 0, updatedAt = 0,
            conflictResolved = false, pending = false, data = data,
        )
    }
}
