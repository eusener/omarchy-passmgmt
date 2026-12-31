package app.omapasswd.android.ui

import androidx.compose.ui.test.hasStateDescription
import androidx.compose.ui.test.hasContentDescription
import androidx.compose.ui.test.hasText
import androidx.compose.ui.test.isSelectable
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.compose.ui.test.onRoot
import androidx.compose.ui.test.performClick
import androidx.test.ext.junit.runners.AndroidJUnit4
import app.omapasswd.ffi.ItemData
import com.github.takahirom.roborazzi.captureRoboImage
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotEquals
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode

/** A aba Gerador (tarefa 7.1). */
@RunWith(AndroidJUnit4::class)
@GraphicsMode(GraphicsMode.Mode.NATIVE)
@Config(qualifiers = PHONE)
class GeneratorTest {
    @get:Rule val compose = createComposeRule()
    private val app = AppHarness(compose)

    private fun openGenerator() {
        app.openVault()
        compose.onNode(hasText("Generator") and isSelectable()).performClick()
        compose.waitForIdle()
    }

    @Test
    fun fraseDeCincoPalavrasECopia() {
        app.fake.random = java.util.Random(7)
        openGenerator()
        app.click("Passphrase")
        compose.onNode(hasContentDescription("Words") and hasStateDescription("5")).assertExists()
        app.click("Copy")
        val first = app.clip.text!!
        app.click("Generate another")
        app.click("Copy")
        val phrase = app.clip.text!!
        assertNotEquals(first, phrase)
        assertEquals(5, phrase.split("-").size)
        app.shows(phrase)
        app.shows("Strength:")
        assertTrue(app.clip.sensitive)
        app.shows("Passphrase copied.")
        compose.onRoot().captureRoboImage("src/test/screenshots/generator_phrase_light.png")
    }

    @Test
    fun salvaASenhaComoLoginNovo() {
        openGenerator()
        app.scrollClick("Save as login")
        app.type("Title", "Conta nova")
        app.click("Save")
        app.shows("Conta nova")
        val login = app.fake.allItems().single().data as ItemData.Login
        assertEquals(20, login.password.length)
        // A mesma senha que o Gerador mostrava.
        app.clickIcon("Back")
        compose.onNode(hasText("Generator") and isSelectable()).performClick()
        compose.waitForIdle()
        app.shows(login.password)
    }
}
