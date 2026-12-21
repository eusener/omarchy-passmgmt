package app.omapasswd.android.ui

import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.onRoot
import androidx.compose.ui.test.performClick
import androidx.test.ext.junit.runners.AndroidJUnit4
import app.omapasswd.android.fake.FakeDeviceSecurity
import app.omapasswd.android.fake.FakeVaultClient
import app.omapasswd.android.fake.TestClock
import app.omapasswd.android.fake.testContainer
import app.omapasswd.android.ui.theme.OmapasswdTheme
import com.github.takahirom.roborazzi.captureRoboImage
import org.junit.Before
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode

/** As telas do bloqueio de tela (tarefa 4.3, D3). */
@RunWith(AndroidJUnit4::class)
@GraphicsMode(GraphicsMode.Mode.NATIVE)
@Config(qualifiers = PHONE)
class ScreenLockTest {
    @get:Rule val compose = createComposeRule()

    @Before
    fun accessibilityChecks() = compose.accessibilityChecks()

    private val fake = FakeVaultClient(TestClock())

    private fun show(secure: Boolean) {
        val container = testContainer(fake, FakeDeviceSecurity(secure))
        compose.setContent { OmapasswdTheme(dynamicColor = false) { AppRoot(container) } }
    }

    @Test
    fun aparelhoSemBloqueioDeTela() {
        show(secure = false)
        compose.onNodeWithText("Set a screen lock").assertIsDisplayed()
        compose.onNodeWithText("Open settings").assertIsDisplayed()
        compose.onRoot().captureRoboImage("src/test/screenshots/no_screen_lock_light.png")
    }

    @Test
    fun comBloqueioVaiParaAEntrada() {
        show(secure = true)
        compose.onNodeWithText("Use the Emergency Kit").assertIsDisplayed()
    }

    @Test
    fun bloqueioDeTelaRemovido() {
        fake.seedAccount()
        show(secure = false)
        compose.onNodeWithText("The saved Secret Key can no longer be read").assertIsDisplayed()
        compose.onRoot().captureRoboImage("src/test/screenshots/screen_lock_removed_light.png")
        compose.onNodeWithText("Sign in again").performClick()
        compose.onNodeWithText("Use the Emergency Kit").assertIsDisplayed()
    }

    @Test
    fun selagemIlegivelComBloqueio() {
        // O bloqueio foi trocado: há bloqueio, mas a chave antiga sumiu.
        fake.seedAccount()
        fake.deviceUnreadable = true
        show(secure = true)
        compose.onNodeWithText("The saved Secret Key can no longer be read").assertIsDisplayed()
    }

    @Test
    fun contaTravada() {
        fake.seedAccount()
        show(secure = true)
        compose.onNodeWithText("Unlock").assertIsDisplayed()
    }
}
