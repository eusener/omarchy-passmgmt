package app.omapasswd.android

import androidx.compose.ui.test.assertIsNotFocused
import androidx.compose.ui.test.isSelectable
import androidx.compose.ui.semantics.SemanticsNode
import androidx.compose.ui.test.hasClickAction
import androidx.compose.ui.test.hasContentDescription
import androidx.compose.ui.test.hasSetTextAction
import androidx.compose.ui.test.hasText
import androidx.compose.ui.test.junit4.accessibility.enableAccessibilityChecks
import androidx.compose.ui.test.junit4.createEmptyComposeRule
import androidx.compose.ui.test.performClick
import androidx.core.view.ViewCompat
import androidx.core.view.WindowInsetsCompat
import androidx.core.view.WindowInsetsControllerCompat
import androidx.test.core.app.ActivityScenario
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import app.omapasswd.android.fake.FakeDeviceSecurity
import app.omapasswd.android.fake.FakeVaultClient
import app.omapasswd.android.fake.TestClock
import app.omapasswd.android.fake.testContainer
import kotlinx.coroutines.runBlocking
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith

/** Nada do cofre fica atrás do teclado de verdade (requisito "Botão de novo item com o teclado aberto"). */
@RunWith(AndroidJUnit4::class)
class KeyboardTest {
    @get:Rule val compose = createEmptyComposeRule()

    @Before
    fun accessibilityChecks() = compose.enableAccessibilityChecks()

    private val app get() = InstrumentationRegistry.getInstrumentation().targetContext.applicationContext as OmapasswdApp

    /** O topo do teclado na janela, em px; a altura da janela com ele fechado. */
    private fun keyboardTop(scenario: ActivityScenario<MainActivity>): Float {
        var top = 0f
        scenario.onActivity {
            val root = it.window.decorView
            top = (root.height - ViewCompat.getRootWindowInsets(root)!!.getInsets(WindowInsetsCompat.Type.ime()).bottom).toFloat()
        }
        return top
    }

    private fun newItem(): SemanticsNode =
        compose.onNode(hasContentDescription(app.getString(R.string.new_item)) and hasClickAction()).fetchSemanticsNode()

    /** O painel da lista pede o foco ao reaparecer; a busca não pode ficar com ele. */
    @Test
    fun voltarParaOCofreNaoAbreOTeclado() {
        val fake = FakeVaultClient(TestClock()).apply { seedAccount() }
        runBlocking { fake.unlock(fake.server.password) }
        app.container = testContainer(fake, FakeDeviceSecurity(true))
        ActivityScenario.launch(MainActivity::class.java).use {
            for (tab in listOf(R.string.nav_settings, R.string.nav_vault)) {
                compose.onNode(hasText(app.getString(tab)) and isSelectable()).performClick()
                compose.waitForIdle()
            }
            compose.onNode(hasText(app.getString(R.string.vault_search)) and hasSetTextAction()).assertIsNotFocused()
        }
    }

    @Test
    fun novoItemEAvisoFicamAcimaDoTeclado() {
        val fake = FakeVaultClient(TestClock()).apply { seedAccount() }
        val vault = fake.vaultId("Pessoal")
        repeat(20) { fake.login(vault, "Login $it", "ana", "senha-longa-$it") }
        runBlocking { fake.unlock(fake.server.password) }
        app.container = testContainer(fake, FakeDeviceSecurity(true))
        ActivityScenario.launch(MainActivity::class.java).use { scenario ->
            compose.waitForIdle()
            val closed = keyboardTop(scenario)
            val before = newItem().boundsInRoot
            val search = compose.onNode(hasText(app.getString(R.string.vault_search)) and hasSetTextAction())

            search.performClick()
            compose.waitUntil("o teclado abre", 10_000) { keyboardTop(scenario) < closed }
            // Espera a animação do teclado terminar.
            var last = -1f
            compose.waitUntil("o teclado para", 10_000) {
                Thread.sleep(200)
                val now = keyboardTop(scenario)
                (now == last).also { last = now }
            }
            compose.waitForIdle()
            val button = newItem()
            val gap = (last - button.boundsInRoot.bottom) / button.layoutInfo.density.density
            assertTrue("o botão está a $gap dp do topo do teclado", gap in 0f..32f)
            assertTrue("o botão cobre a busca", button.boundsInRoot.top >= search.fetchSemanticsNode().boundsInRoot.bottom)

            // Um aviso com o teclado aberto também fica acima dele.
            val copy = hasContentDescription(app.getString(R.string.copy_of, "|", "").substringBefore("|"), substring = true) and hasClickAction()
            compose.onAllNodes(copy)[0].performClick()
            val notice = hasText(app.getString(R.string.copied, "", 90).substringBefore("90").trim(), substring = true)
            compose.waitUntil("o aviso aparece", 10_000) { compose.onAllNodes(notice).fetchSemanticsNodes().isNotEmpty() }
            val bottom = compose.onNode(notice).fetchSemanticsNode().boundsInRoot.bottom
            assertTrue("o aviso está atrás do teclado", bottom <= keyboardTop(scenario))

            scenario.onActivity { WindowInsetsControllerCompat(it.window, it.window.decorView).hide(WindowInsetsCompat.Type.ime()) }
            compose.waitUntil("o teclado fecha", 10_000) { keyboardTop(scenario) == closed }
            compose.waitForIdle()
            assertEquals(before, newItem().boundsInRoot)
        }
    }
}
