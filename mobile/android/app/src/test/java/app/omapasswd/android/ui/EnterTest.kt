package app.omapasswd.android.ui

import androidx.compose.ui.test.assert
import androidx.compose.ui.test.assertIsNotEnabled
import androidx.compose.ui.test.hasText
import androidx.compose.ui.test.isToggleable
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.compose.ui.test.onRoot
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performTextReplacement
import androidx.test.ext.junit.runners.AndroidJUnit4
import app.omapasswd.android.platform.BiometricAvailability
import com.github.takahirom.roborazzi.captureRoboImage
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode

/** "Entrar no aparelho" e "Conferir o servidor antes de confiar" (tarefa 5.2). */
@RunWith(AndroidJUnit4::class)
@GraphicsMode(GraphicsMode.Mode.NATIVE)
@Config(qualifiers = PHONE)
class EnterTest {
    @get:Rule val compose = createComposeRule()
    private val app = AppHarness(compose)
    private val fake get() = app.fake
    private val s get() = fake.server

    private fun kitTyped(email: String = s.email, secretKey: String = s.secretKey) {
        app.click("Use the Emergency Kit")
        app.type("Server", s.url)
        app.type("Email", email)
        app.type("Secret Key", secretKey)
        app.click("Continue")
    }

    @Test
    fun boasVindas() {
        app.show()
        app.shows("Scan the QR from your computer")
        app.shows("Use the Emergency Kit")
        app.shows("Create an account with an invite")
        compose.onRoot().captureRoboImage("src/test/screenshots/welcome_light.png")
    }

    @Test
    fun entrarPeloQrDoDesktop() {
        app.show()
        app.click("Scan the QR from your computer")
        app.qr = s.pairQr
        app.click("Simulate QR")
        // A conta e o servidor vêm pelo canal cifrado, para o usuário confirmar.
        app.shows(s.email)
        app.shows(s.url)
        compose.onRoot().captureRoboImage("src/test/screenshots/pair_confirm_light.png")
        app.click("Yes, continue")
        app.type("Master password", s.password)
        app.click("Sign in")
        app.unlocked()
        assertEquals(s.accountId, fake.account()?.accountId)
    }

    @Test
    fun qrDeInclusaoExpirado() {
        fake.pairExpired = true
        app.show()
        app.click("Scan the QR from your computer")
        app.qr = s.pairQr
        app.click("Simulate QR")
        app.shows("This QR expired or was already used")
        // Continua lendo: dá para tentar o QR novo.
        fake.pairExpired = false
        app.click("Simulate QR")
        app.shows("Yes, continue")
    }

    @Test
    fun entrarPeloQrDoEmergencyKit() {
        app.show()
        app.click("Use the Emergency Kit")
        app.click("Scan the Kit QR")
        app.qr = fake.kitQr()
        app.click("Simulate QR")
        app.shows(s.fingerprint)
        compose.onRoot().captureRoboImage("src/test/screenshots/fingerprint_light.png")
        app.click("It matches")
        app.type("Master password", s.password)
        app.click("Sign in")
        app.unlocked()
        // Aparelho na lista de dispositivos, como celular.
        val me = kotlinx.coroutines.runBlocking { fake.devices() }.single { it.current }
        assertEquals("mobile" to "Pixel de teste", me.kind to me.name)
    }

    @Test
    fun senhaErradaNoEmergencyKitNaoDizQualCampo() {
        app.show()
        kitTyped()
        app.click("It matches")
        app.type("Master password", "errada")
        app.click("Sign in")
        app.shows("Wrong email, password or Secret Key.")
        assertNull("nenhum dispositivo registrado", fake.account())
    }

    @Test
    fun impressaoDigitalRecusadaNaoEnviaCredenciais() {
        app.show()
        kitTyped()
        app.click("It does not match")
        app.shows("Nothing was sent.")
        app.shows("Use the Emergency Kit")
        assertEquals(0, fake.credentialsSent)
        assertNull(fake.account())
    }

    @Test
    fun conviteInvalidoMantemOsCampos() {
        app.show()
        app.click("Create an account with an invite")
        app.type("Server", s.url)
        app.type("Invite code", "convite-usado")
        app.type("Email", "bia@exemplo.com")
        app.click("Continue")
        app.click("It matches")
        app.type("New master password", "uma senha nova longa")
        app.type("Repeat the master password", "uma senha nova longa")
        app.click("Create account")
        app.shows("The invite is invalid or has already been used.")
        app.field("Server").assert(hasText(s.url))
        app.field("Invite code").assert(hasText("convite-usado"))
        app.field("Email").assert(hasText("bia@exemplo.com"))
        assertNull(fake.account())
    }

    @Test
    fun criarContaComConviteMostraASecretKey() {
        app.show()
        app.click("Create an account with an invite")
        app.type("Server", s.url)
        app.type("Invite code", s.invite)
        app.type("Email", "bia@exemplo.com")
        app.click("Continue")
        app.click("It matches")
        app.type("New master password", "uma senha nova longa")
        app.type("Repeat the master password", "outra")
        app.click("Create account")
        app.shows("The passwords are not the same.")
        assertEquals(0, fake.credentialsSent)
        // Corrige a repetição.
        app.field("Repeat the master password").performTextReplacement("uma senha nova longa")
        app.click("Create account")
        app.shows("Save your Emergency Kit")
        app.shows(s.secretKey)
        compose.onRoot().captureRoboImage("src/test/screenshots/new_account_kit_light.png")
        app.click("I saved it")
        app.unlocked()
        assertEquals("bia@exemplo.com", fake.account()?.email)
    }

    @Test
    fun entradaInterrompidaVoltaAsBoasVindas() {
        app.show()
        app.click("Use the Emergency Kit")
        app.click("Scan the Kit QR")
        app.qr = fake.kitQr()
        app.click("Simulate QR")
        app.click("It matches")
        app.field("Master password").assertExists()
        app.restart()
        app.shows("Use the Emergency Kit")
        assertNull("sem conta parcial", fake.account())
        assertEquals(0, fake.credentialsSent)
    }

    @Test
    fun outraContaNoAparelhoPedeConfirmacao() {
        fake.seedAccount()
        fake.deviceUnreadable = true
        fake.server = s.copy(accountId = "conta-2", email = "bia@exemplo.com")
        app.show()
        app.click("Sign in again")
        kitTyped()
        app.click("It matches")
        app.type("Master password", s.password)
        app.click("Sign in")
        app.shows("Switch accounts?")
        app.click("Switch accounts")
        app.unlocked()
        assertEquals("conta-2", fake.account()?.accountId)
    }

    @Test
    fun biometriaLigadaNaEntrada() {
        app.show()
        kitTyped()
        app.click("It matches")
        app.type("Master password", s.password)
        compose.onNode(isToggleable()).performClick()
        app.click("Sign in")
        app.unlocked()
        assertTrue(app.bio.isEnrolled())
        assertTrue(fake.biometricStatus().enabled)
    }

    @Test
    fun aparelhoSemBiometriaForteDesativaAOpcao() {
        app.bio.availability = BiometricAvailability.NoStrongBiometric
        app.show()
        kitTyped()
        app.click("It matches")
        compose.onNode(isToggleable()).assertIsNotEnabled()
        app.shows("This phone has no strong biometrics.")
    }
}
