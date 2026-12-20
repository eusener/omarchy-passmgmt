package app.omapasswd.android.ui

import androidx.compose.ui.test.junit4.createComposeRule
import androidx.test.ext.junit.runners.AndroidJUnit4
import app.omapasswd.ffi.ItemData
import org.junit.Assert.assertEquals
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.annotation.Config

/** A leitura de QR de 2FA (tarefa 6.7). */
@RunWith(AndroidJUnit4::class)
@Config(qualifiers = PHONE)
class Scan2faTest {
    @get:Rule val compose = createComposeRule()
    private val app = AppHarness(compose)
    private val qr = "otpauth://totp/LojaOnline:ana?secret=JBSWY3DPEHPK3PXP&issuer=LojaOnline"

    private fun scan() {
        app.fake.seedAccount()
        val p = app.fake.vaultId("Pessoal")
        app.fake.login(p, "Loja Online", "ana@exemplo.com", "s3nha-da-loja")
        app.fake.login(p, "Banco Exemplo", "ana.silva", "s3nha-do-banco")
        app.openVault()
        app.clickIcon("New item")
        app.click("2FA code")
    }

    @Test
    fun guardaNoLoginSugerido() {
        scan()
        app.qr = qr
        app.click("Simulate QR")
        app.shows("LojaOnline · ana")
        app.shows(app.fake.totpCode(qr).code.chunked(3).joinToString(" "))
        app.click("Save in “Loja Online”")
        // O login passa a mostrar o código 2FA.
        app.shows("2FA code")
        assertEquals(qr, (app.fake.allItems().single { it.title == "Loja Online" }.data as ItemData.Login).totp)
    }

    @Test
    fun guardaNumLoginNovo() {
        scan()
        app.qr = qr
        app.click("Simulate QR")
        app.click("Save in a new login")
        app.field("Title").assertExists()
        app.click("Save")
        val novo = app.fake.allItems().single { it.title == "LojaOnline" }.data as ItemData.Login
        assertEquals("ana" to qr, novo.username to novo.totp)
    }

    @Test
    fun qrQueNaoEDe2fa() {
        scan()
        app.qr = "https://exemplo.com/promo"
        app.click("Simulate QR")
        app.shows("This QR is not for two-step verification.")
        // Continua procurando.
        app.qr = qr
        app.click("Simulate QR")
        app.shows("LojaOnline · ana")
    }

    @Test
    fun chaveDigitada() {
        scan()
        app.click("Type the code")
        app.type("QR text", "JBSWY3DPEHPK3PXP")
        app.click("Continue")
        app.shows("Save in a new login")
    }
}
