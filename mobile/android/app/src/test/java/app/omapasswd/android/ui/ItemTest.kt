package app.omapasswd.android.ui

import androidx.compose.ui.test.assertIsSelected
import androidx.compose.ui.test.hasClickAction
import androidx.compose.ui.test.hasContentDescription
import androidx.compose.ui.test.hasText
import androidx.compose.ui.test.isSelectable
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.compose.ui.test.onRoot
import androidx.compose.ui.test.performClick
import androidx.test.ext.junit.runners.AndroidJUnit4
import app.omapasswd.android.fake.FakeVaultClient
import app.omapasswd.ffi.ItemData
import app.omapasswd.ffi.WifiSecurity
import com.github.takahirom.roborazzi.captureRoboImage
import java.time.Duration
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotEquals
import app.omapasswd.ffi.FfiException
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode

const val TOTP = "otpauth://totp/Banco:ana?secret=JBSWY3DPEHPK3PXP&issuer=Banco"

/** O detalhe do item (tarefa 6.3). */
@RunWith(AndroidJUnit4::class)
@GraphicsMode(GraphicsMode.Mode.NATIVE)
@Config(qualifiers = PHONE)
class ItemTest {
    @get:Rule val compose = createComposeRule()
    private val app = AppHarness(compose)
    private val fake get() = app.fake

    private fun open(title: String) {
        app.click(title)
    }

    private fun icon(desc: String) = compose.onNode(hasContentDescription(desc) and hasClickAction())

    @Test
    fun revelarECopiarASenha() {
        fake.seedAccount()
        fake.login(fake.vaultId("Pessoal"), "Banco Exemplo", "ana.silva", "s3nha-do-banco")
        app.openVault()
        open("Banco Exemplo")
        compose.onNode(hasText("s3nha-do-banco")).assertDoesNotExist()
        icon("Show password").performClick()
        app.shows("s3nha-do-banco")
        icon("Copy password").performClick()
        compose.waitForIdle()
        assertEquals("s3nha-do-banco", app.clip.text)
    }

    @Test
    fun codigo2faTrocaAoFimDoPeriodo() {
        fake.seedAccount()
        fake.login(fake.vaultId("Pessoal"), "Banco Exemplo", "ana.silva", "s3nha-do-banco", totp = TOTP)
        app.openVault()
        open("Banco Exemplo")
        val first = fake.totpCode(TOTP).code
        app.shows(first.chunked(3).joinToString(" "))
        compose.onRoot().captureRoboImage("src/test/screenshots/item_login_light.png")
        app.clock.advance(Duration.ofSeconds(30))
        compose.mainClock.advanceTimeBy(1_100)
        compose.waitForIdle()
        val next = fake.totpCode(TOTP).code
        assertNotEquals(first, next)
        app.shows(next.chunked(3).joinToString(" "))
    }

    @Test
    fun relogioDoAparelhoErrado() {
        fake.seedAccount()
        fake.clockWarning = true
        fake.login(fake.vaultId("Pessoal"), "Banco Exemplo", "ana.silva", "s3nha-do-banco", totp = TOTP)
        app.openVault()
        open("Banco Exemplo")
        app.shows("This phone's clock differs from the server's")
    }

    @Test
    fun senhaReutilizada() {
        fake.seedAccount()
        val p = fake.vaultId("Pessoal")
        fake.login(p, "Banco Exemplo", "ana.silva", "Mesma-Senha-Forte-123")
        fake.login(p, "Portal da prefeitura", "ana.silva", "Mesma-Senha-Forte-123")
        app.openVault()
        open("Banco Exemplo")
        app.shows("This password is used in 2 items.")
        app.click("See in Security")
        compose.onNode(hasText("Security") and isSelectable()).assertIsSelected()
    }

    @Test
    fun cofreSomenteLeitura() {
        fake.seedAccount()
        val w = fake.addVault("Trabalho", shared = true, readOnly = true)
        fake.login(w, "Intranet", "ana.silva", "senha-da-intranet")
        app.openVault()
        compose.onNode(hasContentDescription("Switch vault") and hasClickAction()).performClick()
        compose.waitForIdle()
        app.click("Trabalho")
        open("Intranet")
        app.shows("You can only view this item")
        icon("Edit").assertDoesNotExist()
        icon("More options").assertDoesNotExist()
        icon("Copy password").performClick()
        compose.waitForIdle()
        assertEquals("senha-da-intranet", app.clip.text)
    }

    @Test
    fun wifiEChaveSsh() {
        fake.seedAccount()
        val p = fake.vaultId("Pessoal")
        fake.put(FakeVaultClient.blank(p, "Wi-Fi Casa", ItemData.WifiNetwork("CasaNet", WifiSecurity.WPA_PSK, "senha-do-wifi", false)))
        fake.put(FakeVaultClient.blank(p, "Homelab", ItemData.SshKey("PRIVADA", "ssh-ed25519 AAAAteste ana@note", "SHA256:abc")))
        app.openVault()
        open("Wi-Fi Casa")
        app.shows("CasaNet")
        app.shows("WPA2")
        icon("Copy password").assertExists()
        compose.onRoot().captureRoboImage("src/test/screenshots/item_wifi_light.png")
        compose.onNode(hasContentDescription("Back") and hasClickAction()).performClick()
        compose.waitForIdle()
        open("Homelab")
        app.shows("ssh-ed25519 AAAAteste ana@note")
        app.shows("SHA256:abc")
        compose.onNode(hasText("PRIVADA")).assertDoesNotExist()
        icon("Copy public key").performClick()
        compose.waitForIdle()
        assertEquals("ssh-ed25519 AAAAteste ana@note", app.clip.text)
    }

    private val gone = "is no longer in this vault. It was deleted or moved on another device."

    private fun openNote(): Pair<String, String> {
        fake.seedAccount()
        val p = fake.vaultId("Pessoal")
        val id = fake.put(FakeVaultClient.blank(p, "Aviso", ItemData.SecureNote).copy(notes = "o segredo da nota")).id
        app.openVault()
        open("Aviso")
        app.shows("o segredo da nota")
        return p to id
    }

    @Test
    fun apagadoEmOutroAparelhoFechaEAvisa() {
        val (p, id) = openNote()
        fake.deleteElsewhere(p, id)
        compose.waitForIdle()
        app.shows("“Aviso” $gone")
        compose.onNode(hasText("o segredo da nota")).assertDoesNotExist()
        icon("Back").assertDoesNotExist()
        icon("New item").assertExists()
    }

    @Test
    fun outroErroNaoFechaODetalhe() {
        openNote()
        fake.getError = FfiException.Internal("falha ao decifrar")
        fake.events.onItemsChanged()
        compose.waitForIdle()
        app.shows("o segredo da nota")
        compose.onNode(hasText(gone, substring = true)).assertDoesNotExist()
    }

    @Test
    fun apagarAquiSoOfereceDesfazer() {
        openNote()
        icon("More options").performClick()
        compose.waitForIdle()
        app.click("Delete")
        app.shows("moved to the trash.")
        compose.onNode(hasText(gone, substring = true)).assertDoesNotExist()
        app.click("Undo")
        open("Aviso")
        app.shows("o segredo da nota")
    }

    @Test
    fun cancelarAEdicaoDeUmItemApagadoFechaODetalhe() {
        val (p, id) = openNote()
        icon("Edit").performClick()
        compose.waitForIdle()
        fake.deleteElsewhere(p, id)
        compose.waitForIdle()
        // A edição continua aberta, sem aviso por cima.
        app.field("Title").assertExists()
        compose.onNode(hasText(gone, substring = true)).assertDoesNotExist()
        icon("Cancel").performClick()
        compose.waitForIdle()
        app.shows("“Aviso” $gone")
        icon("New item").assertExists()
    }
}
