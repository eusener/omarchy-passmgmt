package app.omapasswd.android.ui

import androidx.compose.ui.test.assertIsEnabled
import androidx.compose.ui.test.assertIsNotEnabled
import androidx.compose.ui.test.hasClickAction
import androidx.compose.ui.test.hasText
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.compose.ui.test.onRoot
import androidx.test.ext.junit.runners.AndroidJUnit4
import app.omapasswd.android.platform.BiometricAvailability
import com.github.takahirom.roborazzi.captureRoboImage
import java.time.Duration
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import android.os.Looper
import androidx.activity.compose.LocalActivity
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.ui.test.onNodeWithContentDescription
import androidx.compose.ui.test.onNodeWithTag
import app.omapasswd.android.ui.theme.OmapasswdTheme
import app.omapasswd.android.ui.unlock.LockedScreen
import app.omapasswd.android.ui.unlock.LockedViewModel
import kotlinx.coroutines.CompletableDeferred
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.Shadows.shadowOf
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode

/** "Cofre travado": senha, atraso e biometria (tarefa 5.3). */
@RunWith(AndroidJUnit4::class)
@GraphicsMode(GraphicsMode.Mode.NATIVE)
@Config(qualifiers = PHONE)
class UnlockTest {
    @get:Rule val compose = createComposeRule()
    private val app = AppHarness(compose)
    private val fake get() = app.fake

    private fun unlockButton() = compose.onNode(hasText("Unlock") and hasClickAction())
    private fun bioButton() = compose.onNode(hasText("Use fingerprint or face") and hasClickAction())

    private fun wrong() {
        app.type("Master password", "errada")
        app.click("Unlock")
    }

    @Test
    fun destravarComASenha() {
        fake.seedAccount()
        app.show()
        app.shows("Vault locked")
        compose.onRoot().captureRoboImage("src/test/screenshots/locked_light.png")
        app.type("Master password", fake.server.password)
        app.click("Unlock")
        app.unlocked()
    }

    @Test
    fun senhaErradaTresVezesEspera() {
        fake.seedAccount()
        app.show()
        repeat(3) { wrong() }
        app.shows("Wrong master password.")
        app.shows("Wait 1 s to try again.")
        app.type("Master password", fake.server.password)
        unlockButton().assertIsNotEnabled()
        app.clock.advance(Duration.ofSeconds(1))
        compose.mainClock.advanceTimeBy(1_500)
        compose.waitForIdle()
        unlockButton().assertIsEnabled()
        app.click("Unlock")
        app.unlocked()
    }

    @Test
    fun oAtrasoSobreviveAoAppFechado() {
        fake.seedAccount()
        app.show()
        repeat(5) { i ->
            if (i > 0) {
                // Espera o atraso passar: tentativas durante ele nem contam.
                app.clock.advance(Duration.ofSeconds(30))
                compose.mainClock.advanceTimeBy(1_500)
                compose.waitForIdle()
            }
            wrong()
        }
        app.restart()
        app.shows("Wait 4 s to try again.")
    }

    @Test
    fun destravarComADigital() {
        fake.seedAccount()
        app.enableBiometric()
        app.show()
        // O pedido abre sozinho e o sensor aceita.
        app.unlocked()
        assertEquals(1, app.bio.prompts)
    }

    @Test
    fun digitalNovaNoAparelhoPedeASenha() {
        fake.seedAccount()
        app.enableBiometric()
        app.bio.invalidated = true
        app.show()
        app.shows("A new fingerprint or face was added to this phone.")
        bioButton().assertDoesNotExist()
        assertFalse(fake.biometricStatus().enabled)
        assertFalse(app.bio.isEnrolled())
    }

    @Test
    fun depoisDeReiniciarPedeASenha() {
        fake.seedAccount()
        app.enableBiometric()
        app.boot.value = 8
        app.show()
        app.shows("The phone restarted")
        bioButton().assertDoesNotExist()
        assertEquals(0, app.bio.prompts)
    }

    @Test
    fun bootCountIlegivelPedeASenha() {
        fake.seedAccount()
        app.enableBiometric()
        app.boot.value = null
        app.show()
        app.shows("The phone restarted")
        assertEquals(0, app.bio.prompts)
    }

    @Test
    fun quatorzeDiasSemASenha() {
        fake.seedAccount()
        app.enableBiometric()
        fake.passwordExpired = true
        app.show()
        app.shows("14 days without the master password")
        assertEquals(0, app.bio.prompts)
    }

    @Test
    fun aparelhoSemBiometriaForte() {
        fake.seedAccount()
        app.enableBiometric()
        app.bio.availability = BiometricAvailability.NoStrongBiometric
        app.show()
        bioButton().assertIsNotEnabled()
        app.shows("This phone has no strong biometrics.")
    }

    @Test
    fun senhaTrocadaNoDesktop() {
        fake.seedAccount()
        app.enableBiometric()
        app.show()
        app.unlocked()
        // O primeiro sync descobre a troca: o `core` desliga a biometria e trava.
        fake.disableBiometric()
        fake.lockFromElsewhere()
        compose.waitForIdle()
        app.shows("The master password changed on another device.")
        bioButton().assertDoesNotExist()
        assertFalse(app.bio.isEnrolled())
        compose.onRoot().captureRoboImage("src/test/screenshots/locked_unlock_changed_light.png")
    }

    @Test
    fun celularComChavesCadastradasNaContaNaoOfereceFido2() {
        fake.seedAccount()
        app.show()
        app.shows("Vault locked")
        for (t in listOf("FIDO", "security key", "Security key", "passkey")) {
            compose.onNode(hasText(t, substring = true, ignoreCase = true)).assertDoesNotExist()
        }
    }

    private fun formHidden() {
        app.shows("Vault locked")
        app.shows(fake.server.email)
        compose.onNodeWithTag("lock").assertExists()
        compose.onNode(hasText("Master password")).assertDoesNotExist()
        unlockButton().assertDoesNotExist()
        bioButton().assertDoesNotExist()
        compose.onNode(hasText("password", substring = true, ignoreCase = true)).assertDoesNotExist()
    }

    private fun formShown() {
        app.field("Master password").assertExists()
        unlockButton().assertExists()
    }

    /** Conta com biometria e o pedido parado na tela. */
    private fun prompting(): CompletableDeferred<Unit> {
        fake.seedAccount()
        app.enableBiometric()
        return CompletableDeferred<Unit>().also { app.bio.hold = it }
    }

    @Test
    fun oPedidoDeBiometriaNaoCobreNada() {
        val hold = prompting()
        app.show()
        formHidden()
        compose.onRoot().captureRoboImage("src/test/screenshots/locked_prompt_light.png")
        // Cancelou ou escolheu a senha: o formulário aparece e o pedido não volta sozinho.
        app.bio.cancel = true
        hold.complete(Unit)
        compose.waitForIdle()
        formShown()
        bioButton().assertExists()
        assertEquals(1, app.bio.prompts)

        // Pedir de novo esconde o formulário outra vez, até a digital abrir o cofre.
        app.bio.cancel = false
        val again = CompletableDeferred<Unit>()
        app.bio.hold = again
        app.click("Use fingerprint or face")
        formHidden()
        val opening = CompletableDeferred<Unit>()
        fake.holdUnlock = opening
        compose.mainClock.autoAdvance = false
        again.complete(Unit)
        shadowOf(Looper.getMainLooper()).idle()
        compose.mainClock.advanceTimeBy(200)
        compose.onNodeWithContentDescription("Opening the vault").assertExists()
        compose.onNode(hasText("Master password")).assertDoesNotExist()
        opening.complete(Unit)
        compose.mainClock.autoAdvance = true
        compose.waitForIdle()
        app.unlocked()
        assertEquals(2, app.bio.prompts)
    }

    @Test
    fun oPedidoDeBiometriaNoEscuro() {
        app.dark = true
        prompting()
        app.show()
        formHidden()
        compose.onRoot().captureRoboImage("src/test/screenshots/locked_prompt_dark.png")
    }

    @Test
    fun erroNoPedidoTrazOFormulario() {
        val hold = prompting()
        app.show()
        formHidden()
        hold.completeExceptionally(IllegalStateException("sensor"))
        compose.waitForIdle()
        formShown()
    }

    @Test
    fun semActivityOFormularioAparece() {
        prompting()
        val vm = LockedViewModel(app.newContainer()) {}
        compose.setContent {
            CompositionLocalProvider(LocalActivity provides null) { OmapasswdTheme { LockedScreen(vm) } }
        }
        compose.waitForIdle()
        formShown()
        assertEquals(0, app.bio.prompts)
    }
}
