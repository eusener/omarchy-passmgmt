package app.omapasswd.android.ui

import androidx.compose.foundation.layout.Box
import app.omapasswd.android.ui.theme.OmapasswdTheme
import androidx.compose.material3.MaterialTheme
import org.junit.Assert.assertTrue
import org.junit.Assert.assertNull
import org.junit.Assert.assertEquals
import androidx.compose.ui.unit.dp
import androidx.compose.ui.text.TextLayoutResult
import androidx.compose.ui.test.hasAnyAncestor
import androidx.compose.ui.semantics.SemanticsActions
import androidx.compose.ui.Modifier
import androidx.compose.material3.Text
import androidx.compose.foundation.layout.width
import androidx.compose.ui.test.hasClickAction
import androidx.compose.ui.test.hasText
import androidx.compose.ui.test.isSelectable
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.compose.ui.test.onRoot
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performScrollTo
import androidx.test.ext.junit.runners.AndroidJUnit4
import com.github.takahirom.roborazzi.captureRoboImage
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode

/**
 * Fonte do sistema em 200% (tarefa 8.2): cada tela principal continua
 * utilizável, com a última ação alcançável rolando a tela.
 */
@RunWith(AndroidJUnit4::class)
@GraphicsMode(GraphicsMode.Mode.NATIVE)
@Config(qualifiers = PHONE, fontScale = 2.0f)
class FontScaleTest {
    @get:Rule val compose = createComposeRule()
    private val app = AppHarness(compose)
    private val fake get() = app.fake

    private fun tab(name: String) {
        compose.onNode(hasText(name) and isSelectable()).performClick()
        compose.waitForIdle()
    }

    private fun reach(text: String) = compose.onNode(hasText(text) and hasClickAction()).performScrollTo().assertExists()

    @Test
    fun destravar() {
        fake.seedAccount()
        app.show()
        app.type("Master password", fake.server.password)
        app.scrollClick("Unlock")
        app.unlocked()
    }

    @Test
    fun cofreEItem() {
        fake.seedAccount()
        val p = fake.vaultId("Pessoal")
        fake.login(p, "Banco Exemplo", "ana.silva", "s3nha-do-banco")
        app.openVault()
        compose.onRoot().captureRoboImage("src/test/screenshots/font200_vault_light.png")
        app.click("Banco Exemplo")
        app.shows("ana.silva")
        compose.onRoot().captureRoboImage("src/test/screenshots/font200_item_light.png")
    }

    @Test
    fun novoLoginSalva() {
        app.openVault()
        app.clickIcon("New item")
        app.click("Login")
        app.type("Title", "Loja")
        app.click("Save")
        app.shows("Loja")
    }

    @Test
    fun geradorSegurancaEAjustes() {
        app.openVault()
        tab("Generator")
        reach("Save as login")
        tab("Security")
        reach("Check now")
        tab("Settings")
        reach("Sign out of this phone")
        compose.onRoot().captureRoboImage("src/test/screenshots/font200_settings_light.png")
    }

    /** Os nomes das abas param de crescer em 130% e ocupam uma linha só. */
    private fun tabNames(vararg names: String) {
        app.openVault()
        for (name in names) {
            val node = compose.onNode(hasText(name) and hasAnyAncestor(isSelectable()), useUnmergedTree = true).fetchSemanticsNode()
            val out = mutableListOf<TextLayoutResult>()
            node.config[SemanticsActions.GetTextLayoutResult].action!!(out)
            assertEquals(name, 1, out.single().lineCount)
            assertEquals(name, 1.3f, out.single().layoutInput.density.fontScale)
            assertNull(textProblem(node))
        }
    }

    @Test
    fun abasInteiras() = tabNames("Vault", "Generator", "Security", "Settings")

    @Test
    @Config(qualifiers = "pt-rBR-$PHONE")
    fun abasInteirasEmPortugues() = tabNames("Cofre", "Gerador", "Segurança", "Ajustes")

    /** A verificação de texto usada em todas as telas pega o defeito que a motivou. */
    @Test
    fun oTestePegaPalavraPartida() {
        compose.setContent {
            OmapasswdTheme { Box { Text("Generator", Modifier.width(80.dp), style = MaterialTheme.typography.labelMedium) } }
        }
        val problem = textProblem(compose.onNode(hasText("Generator")).fetchSemanticsNode())
        assertTrue("$problem", problem!!.startsWith("partido"))
    }
}
