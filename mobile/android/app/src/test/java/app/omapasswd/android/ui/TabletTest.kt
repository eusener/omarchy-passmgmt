package app.omapasswd.android.ui

import org.junit.Assert.assertEquals
import app.omapasswd.android.ui.components.Relief
import app.omapasswd.android.R
import androidx.compose.ui.test.assertTextContains
import androidx.compose.ui.test.performTextReplacement
import androidx.compose.ui.test.assertIsSelected
import androidx.compose.ui.test.hasClickAction
import androidx.compose.ui.test.hasContentDescription
import androidx.compose.ui.test.hasText
import androidx.compose.ui.test.isSelected
import androidx.compose.ui.test.junit4.StateRestorationTester
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.compose.ui.test.onRoot
import androidx.compose.ui.test.performClick
import androidx.test.ext.junit.runners.AndroidJUnit4
import com.github.takahirom.roborazzi.captureRoboImage
import androidx.compose.ui.unit.DpSize
import androidx.compose.ui.unit.dp
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode

/** O cofre no tablet: lista e detalhe lado a lado (tarefa 8.1). */
@RunWith(AndroidJUnit4::class)
@GraphicsMode(GraphicsMode.Mode.NATIVE)
@Config(qualifiers = TABLET)
class TabletTest {
    @get:Rule val compose = createComposeRule()
    private val app = AppHarness(compose)
    private val fake get() = app.fake

    private fun seed() {
        fake.seedAccount()
        val p = fake.vaultId("Pessoal")
        fake.login(p, "Banco Exemplo", "ana.silva", "s3nha-do-banco")
        fake.login(p, "E-mail pessoal", "ana@exemplo.com", "outra-senha")
        fake.login(p, "Portal da prefeitura", "ana.silva", "mais-uma")
    }

    /** A linha da lista, não o título do detalhe. */
    private fun row(title: String) = compose.onNode(hasText(title) and hasClickAction())

    @Test
    fun escolherItemMostraDetalheAoLado() {
        seed()
        app.openVault()
        app.shows("Pick an item to see its details.")
        row("Banco Exemplo").performClickAndWait()
        // O detalhe ao lado, sem a seta de voltar; a lista continua, com o item destacado.
        compose.onNode(hasContentDescription("Edit")).assertExists()
        compose.onNode(hasContentDescription("Back")).assertDoesNotExist()
        row("E-mail pessoal").assertExists()
        row("Banco Exemplo").assertIsSelected()
        compose.onRoot().captureRoboImage("src/test/screenshots/tablet_vault_item_light.png")

        row("Portal da prefeitura").performClickAndWait()
        compose.onNode(hasText("Portal da prefeitura") and isSelected()).assertExists()
    }

    /** O item ao lado da lista não muda o fundo para o do item sozinho. */
    @Test
    fun fundoDaListaComOItemAoLado() {
        seed()
        app.onlyTabs = true
        app.openVault()
        row("Banco Exemplo").performClickAndWait()
        compose.onNode(hasContentDescription("Edit")).assertExists()
        assertEquals(Relief.WIDE, app.relief)
    }

    /**
     * Estreitar a janela (tela dividida) recria a activity, como girar: o app
     * não trata `configChanges`. Ida e volta, o item continua aberto.
     */
    @Test
    fun estreitarEAlargarMantemOItem() {
        seed()
        val restore = StateRestorationTester(compose)
        app.openVault(restore)
        row("Banco Exemplo").performClickAndWait()

        app.window = DpSize(600.dp, 800.dp)
        restore.emulateSavedInstanceStateRestore()
        compose.waitForIdle()
        compose.onNode(hasContentDescription("Back")).assertExists()
        compose.onNode(hasText("E-mail pessoal")).assertDoesNotExist()

        app.window = null
        restore.emulateSavedInstanceStateRestore()
        compose.waitForIdle()
        compose.onNode(hasContentDescription("Back")).assertDoesNotExist()
        row("Banco Exemplo").assertIsSelected()
    }

    @Test
    fun girarParaRetratoMantemOItem() {
        seed()
        val restore = StateRestorationTester(compose)
        app.openVault(restore)
        row("Banco Exemplo").performClickAndWait()

        // Em retrato o tablet tem 800 dp: uma coluna só. Girar recria a tela.
        app.window = DpSize(800.dp, 1280.dp)
        restore.emulateSavedInstanceStateRestore()
        compose.waitForIdle()

        app.shows("Banco Exemplo")
        compose.onNode(hasContentDescription("Edit")).assertExists()
        compose.onNode(hasText("E-mail pessoal")).assertDoesNotExist()
        // Voltar leva para a lista.
        app.clickIcon("Back")
        row("E-mail pessoal").assertExists()
    }

    @Test
    fun girarDuranteAEdicaoMantemOTexto() {
        seed()
        val restore = StateRestorationTester(compose)
        app.openVault(restore)
        row("Banco Exemplo").performClickAndWait()
        app.clickIcon("Edit")
        app.field("Title").performTextReplacement("Banco Novo")

        app.window = DpSize(800.dp, 1280.dp)
        restore.emulateSavedInstanceStateRestore()
        compose.waitForIdle()
        app.field("Title").assertTextContains("Banco Novo")
    }

    /** O botão da barra lateral abre a folha a partir de qualquer aba, e existe uma vez só. */
    @Test
    fun novoItemPelaBarraLateral() {
        seed()
        app.openVault()
        app.tab(R.string.nav_settings)
        app.clickIcon("New item")
        app.click("Login")
        app.field("Title").assertExists()
    }

    private fun androidx.compose.ui.test.SemanticsNodeInteraction.performClickAndWait() {
        performClick()
        compose.waitForIdle()
    }

    private val gone = "is no longer in this vault. It was deleted or moved on another device."

    @Test
    fun apagadoEmOutroAparelhoEsvaziaOPainel() {
        seed()
        app.openVault()
        row("Banco Exemplo").performClickAndWait()
        val item = fake.allItems().single { it.title == "Banco Exemplo" }
        fake.deleteElsewhere(item.vaultId, item.id)
        compose.waitForIdle()
        app.shows("“Banco Exemplo” $gone")
        app.shows("Pick an item to see its details.")
        compose.onNode(hasContentDescription("Edit")).assertDoesNotExist()
        row("E-mail pessoal").assertExists()
    }

    @Test
    fun cancelarAEdicaoDeUmItemApagadoEsvaziaOPainel() {
        seed()
        app.openVault()
        row("Banco Exemplo").performClickAndWait()
        app.clickIcon("Edit")
        val item = fake.allItems().single { it.title == "Banco Exemplo" }
        fake.deleteElsewhere(item.vaultId, item.id)
        compose.waitForIdle()
        app.field("Title").assertExists()
        app.clickIcon("Cancel")
        app.shows("“Banco Exemplo” $gone")
        app.shows("Pick an item to see its details.")
    }

    @Test
    fun apagadoDepoisDeVerOutroItemNaoVoltaAoAnterior() {
        seed()
        app.openVault()
        row("E-mail pessoal").performClickAndWait()
        row("Banco Exemplo").performClickAndWait()
        val item = fake.allItems().single { it.title == "Banco Exemplo" }
        fake.deleteElsewhere(item.vaultId, item.id)
        compose.waitForIdle()
        app.shows("“Banco Exemplo” $gone")
        app.shows("Pick an item to see its details.")
    }
}
