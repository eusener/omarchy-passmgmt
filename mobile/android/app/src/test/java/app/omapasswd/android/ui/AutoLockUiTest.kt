package app.omapasswd.android.ui

import androidx.compose.ui.test.junit4.createComposeRule
import androidx.test.ext.junit.runners.AndroidJUnit4
import java.time.Duration
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.annotation.Config

/** O app inteiro diante dos gatilhos de bloqueio (tarefa 5.4). */
@RunWith(AndroidJUnit4::class)
@Config(qualifiers = PHONE)
class AutoLockUiTest {
    @get:Rule val compose = createComposeRule()
    private val app = AppHarness(compose)

    private fun open() {
        app.fake.seedAccount()
        app.show()
        app.type("Master password", app.fake.server.password)
        app.click("Unlock")
        app.unlocked()
    }

    @Test
    fun irParaOutroApp() {
        open()
        app.container.autoLock.left()
        compose.waitForIdle()
        app.shows("Vault locked")
        app.shows("Locked when you left the app.")
    }

    @Test
    fun gatilhoDesligado() {
        open()
        app.container.lockSettings.onLeave = false
        app.container.autoLock.left()
        app.clock.advance(Duration.ofMinutes(2))
        app.container.autoLock.returned()
        compose.waitForIdle()
        app.unlocked()
    }

    @Test
    fun inatividade() {
        open()
        app.clock.advance(Duration.ofMinutes(10))
        app.container.autoLock.tick()
        compose.waitForIdle()
        app.shows("Locked after a while without use.")
    }

    @Test
    fun seletorDeArquivos() {
        open()
        app.container.autoLock.expectExit()
        app.container.autoLock.left()
        compose.waitForIdle()
        app.unlocked()
    }

    @Test
    fun botaoTravar() {
        open()
        app.clickIcon("Lock")
        app.shows("You locked the vault.")
    }
}
