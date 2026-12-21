package app.omapasswd.android.ui

import androidx.compose.ui.test.assertIsSelected
import androidx.compose.ui.test.hasText
import androidx.compose.ui.test.isSelectable
import androidx.compose.ui.test.performScrollTo
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.onRoot
import androidx.compose.ui.test.performClick
import androidx.test.ext.junit.runners.AndroidJUnit4
import app.omapasswd.android.fake.FakeAppLanguage
import app.omapasswd.android.fake.FakeVaultClient
import app.omapasswd.android.fake.TestClock
import app.omapasswd.android.fake.testContainer
import app.omapasswd.android.ui.theme.OmapasswdTheme
import com.github.takahirom.roborazzi.captureRoboImage
import kotlinx.coroutines.runBlocking
import org.junit.Assert.assertEquals
import org.junit.Before
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode

/** Telas em pt-BR e o seletor de idioma (tarefa 4.4). A troca real é testada no emulador. */
@RunWith(AndroidJUnit4::class)
@GraphicsMode(GraphicsMode.Mode.NATIVE)
@Config(qualifiers = "pt-rBR-$PHONE")
class LanguageTest {
    @get:Rule val compose = createComposeRule()

    @Before
    fun accessibilityChecks() = compose.accessibilityChecks()

    @Test
    fun abasEmPortuguesESeletorDeIdioma() {
        val fake = FakeVaultClient(TestClock()).apply { seedAccount() }
        runBlocking { fake.unlock(fake.server.password) }
        val language = FakeAppLanguage()
        compose.setContent { OmapasswdTheme(dynamicColor = false) { AppRoot(testContainer(fake, language = language)) } }

        for (label in listOf("Cofre", "Gerador", "Segurança", "Ajustes")) compose.onNode(hasText(label) and isSelectable()).assertExists()
        compose.onNode(hasText("Ajustes") and isSelectable()).performClick()
        compose.onRoot().captureRoboImage("src/test/screenshots/settings_light_pt.png")
        compose.onNodeWithText("Padrão do sistema").assertIsSelected()
        compose.onNodeWithText("English").performScrollTo().performClick()
        compose.onNodeWithText("English").assertIsSelected()
        compose.onNodeWithText("Padrão do sistema").performScrollTo().performClick()
        assertEquals(listOf("en", null), language.changes)
    }
}
