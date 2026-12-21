package app.omapasswd.android

import androidx.compose.ui.test.hasText
import androidx.compose.ui.test.isSelectable
import androidx.compose.ui.test.junit4.createEmptyComposeRule
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performScrollTo
import androidx.test.core.app.ActivityScenario
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import app.omapasswd.android.fake.FakeDeviceSecurity
import app.omapasswd.android.fake.FakeVaultClient
import app.omapasswd.android.fake.TestClock
import app.omapasswd.android.fake.testContainer
import app.omapasswd.android.platform.SystemAppLanguage
import kotlinx.coroutines.runBlocking
import org.junit.After
import org.junit.Before
import androidx.compose.ui.test.junit4.accessibility.enableAccessibilityChecks
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith

/** Escolher o idioma só do app troca as telas na hora (tarefa 4.4, D11). */
@RunWith(AndroidJUnit4::class)
class LanguageSwitchTest {
    @get:Rule val compose = createEmptyComposeRule()

    @Before
    fun accessibilityChecks() = compose.enableAccessibilityChecks()

    private val app get() = InstrumentationRegistry.getInstrumentation().targetContext.applicationContext as OmapasswdApp
    private val language get() = SystemAppLanguage(app)

    @Before
    fun startInPortuguese() = InstrumentationRegistry.getInstrumentation().runOnMainSync { language.set("pt-BR") }

    @After
    fun backToSystem() = InstrumentationRegistry.getInstrumentation().runOnMainSync { language.set(null) }

    @Test
    fun portuguesParaIngles() {
        val fake = FakeVaultClient(TestClock()).apply { seedAccount() }
        runBlocking { fake.unlock(fake.server.password) }
        app.container = testContainer(fake, FakeDeviceSecurity(true), language)
        ActivityScenario.launch(MainActivity::class.java).use {
            compose.onNode(hasText("Ajustes") and isSelectable()).performClick()
            compose.onNodeWithText("English").performScrollTo().performClick()
            // O Android recria a tela no idioma novo.
            compose.waitUntil(10_000) { compose.onAllNodes(hasText("Settings") and isSelectable()).fetchSemanticsNodes().isNotEmpty() }
            compose.onNode(hasText("Vault") and isSelectable()).performClick()
        }
    }
}
