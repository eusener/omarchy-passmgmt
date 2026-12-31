package app.omapasswd.android.ui

import org.junit.Assert.assertTrue
import androidx.compose.ui.test.assertIsNotSelected
import androidx.compose.ui.test.assertIsSelected
import androidx.compose.ui.test.hasClickAction
import androidx.compose.ui.test.hasContentDescription
import androidx.compose.ui.test.hasText
import androidx.compose.ui.test.isSelectable
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.compose.ui.test.onAllNodesWithText
import androidx.compose.ui.test.onRoot
import androidx.compose.ui.test.performClick
import androidx.test.ext.junit.runners.AndroidJUnit4
import com.github.takahirom.roborazzi.captureRoboImage
import org.junit.Assert.assertEquals
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode

/** A aba Segurança e a verificação ao salvar (tarefa 7.2, "Watchtower no celular"). */
@RunWith(AndroidJUnit4::class)
@GraphicsMode(GraphicsMode.Mode.NATIVE)
@Config(qualifiers = PHONE)
class SecurityTest {
    @get:Rule val compose = createComposeRule()
    private val app = AppHarness(compose)
    private val fake get() = app.fake

    private fun security() {
        compose.onNode(hasText("Security") and isSelectable()).performClick()
        compose.waitForIdle()
    }

    private fun card(label: String) = app.click(label)

    @Test
    fun verAsReutilizadas() {
        fake.seedAccount()
        val p = fake.vaultId("Pessoal")
        fake.login(p, "Banco Exemplo", "ana.silva", "Mesma-Senha-Forte-123")
        fake.login(p, "Portal da prefeitura", "ana.silva", "Mesma-Senha-Forte-123")
        fake.login(p, "Roteador antigo", "admin", "abcdefgh")
        app.openVault()
        security()
        card("Reused")
        app.shows("Same as “Portal da prefeitura”")
        app.shows("Same as “Banco Exemplo”")
        compose.onNode(hasText("Roteador antigo")).assertDoesNotExist()
        assertEquals(2, compose.onAllNodesWithText("Change").fetchSemanticsNodes().size)
        compose.onRoot().captureRoboImage("src/test/screenshots/security_reused_light.png")

        // "Trocar" abre a edição do item.
        compose.onAllNodesWithText("Change")[0].performClick()
        compose.waitForIdle()
        app.shows("Edit")
    }

    private fun width(label: String) = compose.onNode(hasText(label) and hasClickAction()).fetchSemanticsNode().boundsInRoot.width

    @Test
    fun vazadasOcupaALarguraTodaEFicaSelecionada() {
        app.openVault()
        security()
        assertTrue(width("Breached") > 3 * width("Reused"))
        assertEquals(width("Reused"), width("Weak"), 2f)
        card("Breached")
        compose.onNode(hasText("Breached") and hasClickAction()).assertIsSelected()
        card("Weak")
        compose.onNode(hasText("Weak") and hasClickAction()).assertIsSelected()
        compose.onNode(hasText("Breached") and hasClickAction()).assertIsNotSelected()
    }

    @Test
    fun semBuscaPorVazamentosNaoHaVazadas() {
        app.prefs.putBoolean("watchtower.breach_check", false)
        app.openVault()
        security()
        compose.onNode(hasText("Breached")).assertDoesNotExist()
        app.listed("Reused")
    }

    @Test
    fun senhaVazadaAoSalvar() {
        fake.breaches["123456"] = 42
        app.openVault()
        app.clickIcon("New item")
        app.click("Login")
        app.type("Title", "Fórum de receitas")
        app.type("Password", "123456")
        app.click("Save")
        // O aviso logo depois de salvar e o do próprio item.
        assertEquals(2, compose.onAllNodesWithText("This password appears in 42 known leaks.", substring = true).fetchSemanticsNodes().size)
        app.clickIcon("Back")
        security()
        card("Breached")
        app.shows("Fórum de receitas")
        app.shows("Seen in 42 leaks")
    }

    @Test
    fun ignorarTiraDaCategoria() {
        fake.seedAccount()
        fake.login(fake.vaultId("Pessoal"), "Roteador antigo", "admin", "abcdefgh")
        app.openVault()
        security()
        card("Weak")
        app.shows("Roteador antigo")
        compose.onNode(hasContentDescription("Options for Roteador antigo") and hasClickAction()).performClick()
        compose.waitForIdle()
        app.click("Ignore")
        app.shows("Nothing to fix here.")
        card("Ignored")
        app.click("Stop ignoring")
        card("Weak")
        app.shows("Roteador antigo")
    }

    @Test
    fun verificacaoCompletaAoDestravarDepoisDe7Dias() {
        fake.seedAccount()
        fake.checkDue = true
        app.openVault()
        assertEquals(1, fake.checks)
    }

    @Test
    fun verificacaoDesligada() {
        fake.seedAccount()
        fake.checkDue = true
        app.prefs.putBoolean("watchtower.breach_check", false)
        fake.breaches["123456"] = 3
        fake.login(fake.vaultId("Pessoal"), "Fórum", "ana", "123456")
        app.openVault()
        assertEquals(0, fake.checks)
        security()
        app.shows("Leak check is off.")
        compose.onNode(hasText("Breached")).assertDoesNotExist()
    }
}
