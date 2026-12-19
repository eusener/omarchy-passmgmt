package app.omapasswd.android.fake

import app.omapasswd.ffi.EnterOutcome
import app.omapasswd.ffi.EnterRequest
import app.omapasswd.ffi.FfiException
import app.omapasswd.ffi.ItemData
import app.omapasswd.ffi.ItemKind
import app.omapasswd.ffi.PassphraseOptions
import app.omapasswd.ffi.PasswordOptions
import app.omapasswd.ffi.Permission
import app.omapasswd.ffi.RegisterRequest
import app.omapasswd.ffi.ShareOutcome
import app.omapasswd.ffi.SyncStatus
import kotlinx.coroutines.test.runTest
import org.junit.Assert.assertArrayEquals
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertThrows
import org.junit.Assert.assertTrue
import org.junit.Test
import java.time.Duration

/** O falso se comporta como o `Client` do FFI nos pontos que as telas usam (tarefa 4.1). */
class FakeVaultClientTest {
    private val clock = TestClock()
    private val fake = FakeVaultClient(clock)
    private val s get() = fake.server

    private suspend fun unlocked(): String {
        fake.seedAccount()
        fake.unlock(s.password)
        return fake.vaults().first().vaultId
    }

    private fun req(fingerprint: String? = s.fingerprint, password: String = s.password) =
        EnterRequest(s.url, s.email, s.secretKey, password, fingerprint, "Pixel")

    @Test
    fun entrarPeloKitConfereServidorESenha() = runTest {
        assertNull(fake.account())
        assertEquals(s.fingerprint, fake.probeServer(s.url))
        val kit = fake.readKitQr(fake.kitQr())
        assertEquals(s.email, kit.email)
        assertThrows(FfiException.Invalid::class.java) { fake.readKitQr("outra coisa") }
        val needs = runCatching { fake.enter(req(fingerprint = null)) }.exceptionOrNull()
        assertEquals(s.fingerprint, (needs as FfiException.NeedsConfirmation).fingerprint)
        assertTrue(runCatching { fake.enter(req(fingerprint = "outra")) }.exceptionOrNull() is FfiException.FingerprintMismatch)
        assertTrue(runCatching { fake.enter(req(password = "errada")) }.exceptionOrNull() is FfiException.BadCredentials)
        val done = fake.enter(req()) as EnterOutcome.Done
        assertEquals(s.email, done.account.email)
        assertFalse(done.reusedCache)
        assertTrue(fake.isUnlocked())
        assertEquals(SyncStatus.IDLE, fake.events.state.value.status)
        fake.offline = true
        assertTrue(runCatching { fake.probeServer(s.url) }.exceptionOrNull() is FfiException.Unavailable)
    }

    @Test
    fun parearECadastrar() = runTest {
        assertTrue(runCatching { fake.pairJoin("errado") }.exceptionOrNull() is FfiException.Invalid)
        assertTrue(runCatching { fake.enterPaired(s.password, "Pixel") }.exceptionOrNull() is FfiException.NotFound)
        fake.pairExpired = true
        assertTrue(runCatching { fake.pairJoin(s.pairQr) }.exceptionOrNull() is FfiException.NotFound)
        fake.pairExpired = false
        assertEquals(s.email, fake.pairJoin(s.pairQr).email)
        assertTrue(fake.enterPaired(s.password, "Pixel") is EnterOutcome.Done)

        val other = FakeVaultClient(clock)
        val reg = RegisterRequest(s.url, "outro", "novo@exemplo.com", "uma senha longa", s.fingerprint, "Pixel")
        assertTrue(runCatching { other.register(reg) }.exceptionOrNull() is FfiException.InviteRejected)
        val done = other.register(reg.copy(invite = s.invite)) as EnterOutcome.Done
        assertEquals("novo@exemplo.com", done.account.email)
    }

    @Test
    fun outraContaPedeConfirmacaoESelagemIlegivelReaproveitaOCache() = runTest {
        val vault = unlocked()
        fake.login(vault, "Banco", "ana", "x")
        fake.server = s.copy(accountId = "conta-2", email = "bia@exemplo.com")
        assertEquals(EnterOutcome.ReplaceOther("ana@exemplo.com"), fake.enter(req()))
        assertTrue(runCatching { fake.finishEnter(false) }.exceptionOrNull() is FfiException.Invalid)
        assertTrue(runCatching { fake.finishEnter(true) }.exceptionOrNull() is FfiException.NotFound)
        fake.enter(req())
        val done = fake.finishEnter(true) as EnterOutcome.Done
        assertEquals(listOf("conta-1"), done.removedAccounts)
        assertTrue(fake.listItems(null, "", emptyList()).isEmpty())

        // O Keystore perdeu a chave: a nova entrada na mesma conta reaproveita os itens.
        val vault2 = fake.vaults().first().vaultId
        fake.login(vault2, "Mercado", "bia", "y")
        fake.deviceUnreadable = true
        assertThrows(FfiException.DeviceUnreadable::class.java) { fake.account() }
        assertTrue(runCatching { fake.unlock(s.password) }.exceptionOrNull() is FfiException.DeviceUnreadable)
        val again = fake.enter(req()) as EnterOutcome.Done
        assertTrue(again.reusedCache)
        assertEquals(listOf("Mercado"), fake.listItems(null, "", emptyList()).map { it.title })
    }

    @Test
    fun destravarComEsperaCrescenteEBiometria() = runTest {
        fake.seedAccount()
        assertTrue(runCatching { fake.vaults() }.exceptionOrNull() is FfiException.Locked)
        repeat(3) { assertTrue(runCatching { fake.unlock("errada") }.exceptionOrNull() is FfiException.BadCredentials) }
        assertEquals(1000uL, fake.unlockWaitMs())
        val tooSoon = runCatching { fake.unlock(s.password) }.exceptionOrNull() as FfiException.TooSoon
        assertEquals(1000uL, tooSoon.waitMs)
        clock.advance(Duration.ofSeconds(1))
        assertEquals(0uL, fake.unlockWaitMs())
        fake.unlock(s.password)
        assertTrue(fake.isUnlocked())

        assertFalse(fake.biometricStatus().enabled)
        assertTrue(runCatching { fake.enableBiometric("errada") }.exceptionOrNull() is FfiException.BadCredentials)
        val kek = fake.enableBiometric(s.password)
        assertTrue(fake.biometricStatus().enabled)
        fake.lock()
        assertEquals(SyncStatus.LOCKED, fake.syncState().status)
        assertTrue(runCatching { fake.unlockWithKek(ByteArray(32)) }.exceptionOrNull() is FfiException.BadCredentials)
        fake.unlockWithKek(kek)
        assertTrue(fake.isUnlocked())
        fake.disableBiometric()
        assertTrue(runCatching { fake.unlockWithKek(kek) }.exceptionOrNull() is FfiException.PasswordRequired)

        fake.signOut()
        assertNull(fake.account())
        assertTrue(runCatching { fake.unlock(s.password) }.exceptionOrNull() is FfiException.NoAccount)
    }

    @Test
    fun itensBuscaCampoTotpLixeiraEHistorico() = runTest {
        val vault = unlocked()
        val banco = fake.login(vault, "Banco Exemplo", "ana", "s3nha", totp = "JBSWY3DPEHPK3PXP")
        fake.login(vault, "Mercado", "ana.m", "outra")
        val before = fake.events.itemsVersion.value

        assertEquals(listOf("Banco Exemplo", "Mercado"), fake.listItems(vault, "", emptyList()).map { it.title })
        assertEquals(listOf("Mercado"), fake.listItems(null, "ana.m", emptyList()).map { it.title })
        assertTrue(fake.listItems(null, "", listOf(ItemKind.CARD)).isEmpty())
        assertEquals("s3nha", fake.field(vault, banco.id, "password"))
        assertTrue(runCatching { fake.field(vault, banco.id, "cvv") }.exceptionOrNull() is FfiException.NotFound)

        // RFC 6238: o segredo de exemplo em 2026-12-19T12:00:00Z.
        val code = fake.totp(vault, banco.id)
        assertEquals(6, code.code.length)
        assertEquals(30uL, code.periodSecs)
        assertEquals(30uL, code.remainingSecs)
        clock.advance(Duration.ofSeconds(10))
        assertEquals(20uL, fake.totp(vault, banco.id).remainingSecs)
        assertEquals(code.code, fake.field(vault, banco.id, "totp"))

        val edited = fake.saveItem(banco.copy(title = "Banco Novo"))
        assertEquals("Banco Novo", fake.getItem(vault, banco.id).title)
        assertTrue(fake.events.itemsVersion.value > before)
        val history = fake.itemHistory(vault, banco.id)
        assertEquals(listOf("Banco Exemplo"), history.map { it.item.title })
        fake.restoreRevision(vault, banco.id, history.first().rev)
        assertEquals("Banco Exemplo", fake.getItem(vault, edited.id).title)

        fake.deleteItem(vault, banco.id)
        assertTrue(runCatching { fake.getItem(vault, banco.id) }.exceptionOrNull() is FfiException.NotFound)
        assertEquals(listOf("Banco Exemplo"), fake.trash().map { it.item.title })
        fake.restoreItem(vault, banco.id)
        assertTrue(fake.trash().isEmpty())
        assertEquals(2uL, fake.vaults().first().itemCount)
    }

    @Test
    fun cofreSoLeituraECriacaoDeTipos() = runTest {
        unlocked()
        val ro = fake.addVault("Família", shared = true, readOnly = true)
        val item = FakeVaultClient.blank(ro, "Nota", ItemData.SecureNote)
        assertTrue(runCatching { fake.saveItem(item) }.exceptionOrNull() is FfiException.ReadOnly)
        val own = fake.vaults().first().vaultId
        val passkey = FakeVaultClient.blank(own, "Passkey", ItemData.Passkey("exemplo.com", "ana"))
        assertTrue(runCatching { fake.saveItem(passkey) }.exceptionOrNull() is FfiException.Invalid)
    }

    @Test
    fun anexosESsh() = runTest {
        val vault = unlocked()
        val note = fake.saveItem(FakeVaultClient.blank(vault, "Contrato", ItemData.SecureNote))
        val info = fake.addAttachment(vault, note.id, "contrato.pdf", fake.openFd("PDF".toByteArray()))
        assertEquals("application/pdf", info.mimeType)
        assertEquals(3uL, info.size)
        val out = fake.openFd(ByteArray(0))
        fake.saveAttachment(vault, note.id, info.id, out)
        assertArrayEquals("PDF".toByteArray(), fake.files[out])
        fake.removeAttachment(vault, note.id, info.id)
        assertTrue(fake.getItem(vault, note.id).attachments.isEmpty())

        val key = fake.createSshKey(vault, null, "ana@pixel")
        assertTrue((key.data as ItemData.SshKey).publicKey.endsWith("ana@pixel"))
        val enc = "-----BEGIN OPENSSH PRIVATE KEY-----\nENCRYPTED\n-----END OPENSSH PRIVATE KEY-----"
        assertTrue(runCatching { fake.importSshKey(vault, null, enc, null) }.exceptionOrNull() is FfiException.NeedsPassphrase)
        assertTrue(runCatching { fake.importSshKey(vault, null, enc, "errada") }.exceptionOrNull() is FfiException.WrongPassphrase)
        assertEquals("Servidor", fake.importSshKey(vault, "Servidor", enc, fake.sshPassphrase).title)
    }

    @Test
    fun syncOfflineEPendencias() = runTest {
        val vault = unlocked()
        fake.offline = true
        val saved = fake.saveItem(FakeVaultClient.blank(vault, "Offline", ItemData.SecureNote))
        assertTrue(saved.pending)
        assertEquals(SyncStatus.OFFLINE, fake.syncNow().status)
        fake.offline = false
        clock.advance(Duration.ofMinutes(1))
        val state = fake.syncNow()
        assertEquals(SyncStatus.IDLE, state.status)
        assertEquals(clock.millis(), state.lastSyncAt)
        assertFalse(fake.getItem(vault, saved.id).pending)
        assertEquals(state, fake.syncState())

        fake.lockFromElsewhere()
        assertFalse(fake.isUnlocked())
        assertEquals(SyncStatus.LOCKED, fake.events.state.value.status)
    }

    @Test
    fun watchtower() = runTest {
        val vault = unlocked()
        val a = fake.login(vault, "A", "ana", "123")
        fake.login(vault, "B", "ana", "123")
        fake.login(vault, "C", "ana", "uma senha bem longa e forte 42")
        fake.breaches["123"] = 1000
        val report = fake.watchtowerCheck(force = true)
        assertEquals(2, report.breached.size)
        assertEquals(1, report.reused.size)
        assertEquals(2, report.weak.size)
        assertEquals(1000uL, fake.checkPassword("123"))
        fake.watchtowerIgnore(vault, a.id, true)
        assertEquals(listOf("A"), fake.watchtowerReport(false).ignored.map { it.title })
        fake.offline = true
        assertEquals("sem rede", fake.watchtowerCheck(false).error)
    }

    @Test
    fun compartilharDispositivosKitEIntegridade() = runTest {
        unlocked()
        val vault = fake.createVault("Casa")
        fake.renameVault(vault, "Família")
        assertEquals("Família", fake.vaults().last().name)
        val ask = fake.shareVault(vault, "bruno@exemplo.com", Permission.WRITE, null) as ShareOutcome.NeedsConfirmation
        assertTrue(runCatching { fake.shareVault(vault, "bruno@exemplo.com", Permission.WRITE, "outra") }.exceptionOrNull() is FfiException.FingerprintMismatch)
        assertEquals(ShareOutcome.Shared("bruno@exemplo.com", Permission.WRITE), fake.shareVault(vault, ask.email, Permission.WRITE, ask.fingerprint))
        val members = fake.vaultMembers(vault)
        assertTrue(members.canManage)
        val bruno = members.members.first { !it.you }
        fake.setMemberPermission(vault, bruno.accountId, Permission.READ)
        assertEquals(Permission.READ, fake.vaultMembers(vault).members.first { !it.you }.permission)
        fake.removeMember(vault, bruno.accountId)
        assertEquals(1, fake.vaultMembers(vault).members.size)

        val incoming = fake.incomingShare("Trabalho", "chefe@exemplo.com", "SHA256:chefe")
        assertEquals(1, fake.pendingShares().size)
        assertTrue(runCatching { fake.acceptShare(incoming, "errada") }.exceptionOrNull() is FfiException.FingerprintMismatch)
        fake.acceptShare(incoming, "SHA256:chefe")
        assertTrue(fake.pendingShares().isEmpty())
        assertTrue(fake.ownFingerprint().startsWith("SHA256:"))
        assertTrue(fake.promotions().isEmpty())
        fake.dismissPromotion(vault, 1u)

        val devices = fake.devices()
        assertEquals(2, devices.size)
        assertTrue(runCatching { fake.revokeDevice(devices.first { it.current }.deviceId, false) }.exceptionOrNull() is FfiException.Invalid)
        assertTrue(fake.revokeDevice("desktop-1", lostOrStolen = true))
        assertTrue(fake.integrity().singleDevice)

        assertTrue(runCatching { fake.emergencyKit("errada") }.exceptionOrNull() is FfiException.BadCredentials)
        val kit = fake.emergencyKit(s.password)
        assertEquals(s.secretKey, fake.readKitQr(kit.qr).secretKey)
    }

    @Test
    fun geradorTotpEForca() {
        val pw = fake.generatePassword(PasswordOptions(20u, true, true, true, true, avoidAmbiguous = true))
        assertEquals(20, pw.length)
        assertTrue(pw.any(Char::isDigit) && pw.any(Char::isUpperCase) && pw.any(Char::isLowerCase))
        assertTrue(pw.none { it in "lIO01" })
        assertThrows(FfiException.Invalid::class.java) { fake.generatePassword(PasswordOptions(8u, false, false, false, false, false)) }
        val phrase = fake.generatePassphrase(PassphraseOptions(4u, "-", capitalize = true, includeDigit = true))
        assertEquals(4, phrase.split('-').size)
        assertTrue(phrase.any(Char::isDigit))

        val info = fake.parseTotp("otpauth://totp/Banco:ana?secret=JBSWY3DPEHPK3PXP&issuer=Banco&digits=8&period=60")
        assertEquals("Banco", info.issuer)
        assertEquals("ana", info.account)
        assertEquals(8u, info.digits)
        assertEquals(60uL, info.periodSecs)
        assertThrows(FfiException.Invalid::class.java) { fake.parseTotp("não é segredo!") }

        assertEquals(0.toUByte(), fake.passwordStrength("123", emptyList()))
        assertEquals(0.toUByte(), fake.passwordStrength("ana-muito-longa-2026", listOf("ana")))
        assertEquals(4.toUByte(), fake.passwordStrength("Uma-Senha-Forte-2026", emptyList()))
    }

    /** Mesmo vetor do RFC 6238 (SHA-1, 8 dígitos, t = 59 s). */
    @Test
    fun totpDoRfc() {
        val spec = TotpSpec.parse("otpauth://totp/x?secret=GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQ&digits=8")
        assertEquals("94287082", spec.code(59_000))
    }
}
