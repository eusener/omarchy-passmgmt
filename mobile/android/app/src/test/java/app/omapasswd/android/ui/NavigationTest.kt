package app.omapasswd.android.ui

import androidx.compose.ui.test.assertIsSelected
import androidx.compose.ui.test.isSelectable
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.onRoot
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.hasText
import androidx.compose.ui.test.isHeading
import androidx.test.ext.junit.runners.AndroidJUnit4
import app.omapasswd.android.fake.FakeVaultClient
import app.omapasswd.android.fake.TestClock
import app.omapasswd.android.fake.testContainer
import app.omapasswd.android.ui.theme.OmapasswdTheme
import com.github.takahirom.roborazzi.captureRoboImage
import kotlinx.coroutines.runBlocking
import org.junit.Before
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode

/** As abas do app destravado (tarefa 4.2). */
@RunWith(AndroidJUnit4::class)
@GraphicsMode(GraphicsMode.Mode.NATIVE)
@Config(qualifiers = PHONE)
class NavigationTest {
    @get:Rule val compose = createComposeRule()

    @Before
    fun accessibilityChecks() = compose.accessibilityChecks()

    private fun show(dark: Boolean = false) {
        val fake = FakeVaultClient(TestClock()).apply { seedAccount() }
        runBlocking { fake.unlock(fake.server.password) }
        compose.setContent {
            OmapasswdTheme(darkTheme = dark, dynamicColor = false) { AppRoot(testContainer(fake)) }
        }
    }

    private fun tab(label: String) = compose.onNode(hasText(label) and isSelectable())

    /** Como nos mockups: no celular, o item aberto ocupa a janela toda, e voltar traz as abas. */
    @Test
    fun asAbasSomemNasTelasInternas() {
        val app = AppHarness(compose)
        app.fake.seedAccount()
        app.fake.login(app.fake.vaultId("Pessoal"), "Banco Exemplo", "ana", "s3nha")
        app.openVault()
        app.click("Banco Exemplo")
        tab("Vault").assertDoesNotExist()
        app.clickIcon("Back")
        tab("Vault").assertIsSelected()
        tab("Settings").performClick()
        app.scrollClick("Trash")
        tab("Settings").assertDoesNotExist()
        app.clickIcon("Back")
        tab("Settings").assertIsSelected()
    }

    @Test
    fun trocaDeAba() {
        show()
        tab("Vault").assertIsSelected()
        // O título do cofre é o nome dele.
        compose.onNode(hasText("Pessoal") and isHeading()).assertExists()
        for (label in listOf("Generator", "Security", "Settings", "Vault")) {
            tab(label).performClick()
            tab(label).assertIsSelected()
            compose.onNode(hasText(if (label == "Vault") "Pessoal" else label) and isHeading()).assertExists()
        }
    }

    @Test
    fun capturaClaro() {
        show(dark = false)
        compose.onRoot().captureRoboImage("src/test/screenshots/main_tabs_light.png")
    }

    @Test
    fun capturaEscuro() {
        show(dark = true)
        compose.onRoot().captureRoboImage("src/test/screenshots/main_tabs_dark.png")
    }

    @Test
    fun ajustesNoEscuro() {
        show(dark = true)
        tab("Settings").performClick()
        compose.onNodeWithText("Language").assertExists()
        compose.onRoot().captureRoboImage("src/test/screenshots/settings_dark.png")
    }
}
