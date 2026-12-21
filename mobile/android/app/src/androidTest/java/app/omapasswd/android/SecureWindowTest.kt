package app.omapasswd.android

import android.view.WindowManager
import androidx.compose.ui.test.hasText
import androidx.compose.ui.test.assertIsSelected
import androidx.compose.ui.test.isSelectable
import androidx.compose.ui.test.junit4.createEmptyComposeRule
import androidx.compose.ui.test.onNodeWithText
import androidx.test.core.app.ActivityScenario
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import app.omapasswd.android.fake.FakeDeviceSecurity
import app.omapasswd.android.fake.FakeVaultClient
import app.omapasswd.android.fake.TestClock
import app.omapasswd.android.fake.testContainer
import kotlinx.coroutines.runBlocking
import org.junit.Assert.assertEquals
import org.junit.Before
import androidx.compose.ui.test.junit4.accessibility.enableAccessibilityChecks
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith

/** `FLAG_SECURE` na janela enquanto o cofre está destravado (tarefa 4.3). */
@RunWith(AndroidJUnit4::class)
class SecureWindowTest {
    @get:Rule val compose = createEmptyComposeRule()

    @Before
    fun accessibilityChecks() = compose.enableAccessibilityChecks()

    private val app get() = InstrumentationRegistry.getInstrumentation().targetContext.applicationContext as OmapasswdApp

    private fun secureFlag(scenario: ActivityScenario<MainActivity>): Int {
        var flags = 0
        scenario.onActivity { flags = it.window.attributes.flags and WindowManager.LayoutParams.FLAG_SECURE }
        return flags
    }

    @Test
    fun destravadoProtegeATelaETravadoNao() {
        val fake = FakeVaultClient(TestClock()).apply { seedAccount() }
        runBlocking { fake.unlock(fake.server.password) }
        app.container = testContainer(fake, FakeDeviceSecurity(true))
        ActivityScenario.launch(MainActivity::class.java).use { scenario ->
            compose.onNode(hasText(app.getString(R.string.nav_vault)) and isSelectable()).assertIsSelected()
            assertEquals(WindowManager.LayoutParams.FLAG_SECURE, secureFlag(scenario))

            runBlocking { fake.lock() }
            compose.waitUntil { secureFlag(scenario) == 0 }
            compose.onNodeWithText(app.getString(R.string.locked_title)).assertExists()
        }
    }
}
