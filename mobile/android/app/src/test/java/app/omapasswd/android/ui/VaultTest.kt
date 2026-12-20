package app.omapasswd.android.ui

import androidx.compose.ui.test.assertIsSelected
import androidx.compose.ui.test.hasClickAction
import androidx.compose.ui.test.hasContentDescription
import androidx.compose.ui.test.hasSetTextAction
import androidx.compose.ui.test.hasText
import androidx.compose.ui.test.isSelectable
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.compose.ui.test.onRoot
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performTextInput
import androidx.test.ext.junit.runners.AndroidJUnit4
import app.omapasswd.ffi.SyncState
import app.omapasswd.ffi.SyncStatus
import com.github.takahirom.roborazzi.captureRoboImage
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode

/** A tela do cofre (tarefa 6.1). */
@RunWith(AndroidJUnit4::class)
@GraphicsMode(GraphicsMode.Mode.NATIVE)
@Config(qualifiers = PHONE)
class VaultTest {
    @get:Rule val compose = createComposeRule()
    private val app = AppHarness(compose)
    private val fake get() = app.fake

    private fun seed() {
        fake.seedAccount()
        val p = fake.vaultId("Pessoal")
        fake.login(p, "Banco Exemplo", "ana.silva", "s3nha-do-banco")
        fake.login(p, "E-mail pessoal", "ana@exemplo.com", "outra-senha")
        fake.login(p, "Portal da prefeitura", "ana.silva", "mais-uma")
        val f = fake.addVault("Família", shared = true)
        fake.login(f, "Streaming da família", "familia@exemplo.com", "senha-da-familia")
    }

    @Test
    fun buscar() {
        seed()
        app.openVault()
        compose.onNode(hasSetTextAction()).performTextInput("banco")
        compose.waitForIdle()
        app.shows("Banco Exemplo")
        compose.onNode(hasText("E-mail pessoal")).assertDoesNotExist()
    }

    @Test
    fun trocarDeCofreZeraBuscaEFiltros() {
        seed()
        app.openVault()
        app.click("Logins")
        compose.onNode(hasSetTextAction()).performTextInput("banco")
        compose.onNode(hasContentDescription("Switch vault") and hasClickAction()).performClick()
        compose.waitForIdle()
        app.shows("shared")
        app.click("Família")
        app.shows("Streaming da família")
        compose.onNode(hasText("Banco Exemplo")).assertDoesNotExist()
        compose.onNode(hasText("All") and isSelectable()).assertIsSelected()
        compose.onNode(hasSetTextAction() and hasText("banco")).assertDoesNotExist()
    }

    @Test
    fun copiarDaLista() {
        seed()
        app.openVault()
        compose.onNode(hasContentDescription("Copy password of Banco Exemplo")).performClick()
        compose.waitForIdle()
        assertEquals("s3nha-do-banco", app.clip.text)
        assertTrue(app.clip.sensitive)
        app.shows("Password copied. The clipboard will be cleared in 90 s.")
    }

    @Test
    fun servidorForaDoAr() {
        seed()
        app.openVault()
        fake.events.onState(SyncState(SyncStatus.OFFLINE, app.clock.millis(), "sem resposta"))
        compose.waitForIdle()
        app.shows("offline · last sync at 12:00")
        compose.onRoot().captureRoboImage("src/test/screenshots/vault_offline_light.png")
    }

    @Test
    fun clienteDesatualizado() {
        seed()
        app.openVault()
        fake.events.onState(SyncState(SyncStatus.UPGRADE_REQUIRED, app.clock.millis(), null))
        compose.waitForIdle()
        app.shows("update omapasswd to sync")
        app.shows("Banco Exemplo")
    }

    @Test
    fun novoItemOfereceOsOitoTipos() {
        seed()
        app.openVault()
        app.clickIcon("New item")
        for (t in listOf("Login", "Card", "Secure note", "Identity", "2FA code", "Wi-Fi network", "SSH key", "Password")) {
            compose.onNode(hasText(t) and hasClickAction()).assertExists()
        }
    }

    @Test
    fun captura() {
        seed()
        app.openVault()
        compose.onRoot().captureRoboImage("src/test/screenshots/vault_light.png")
    }
}
