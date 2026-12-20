package app.omapasswd.android.ui

import androidx.compose.ui.test.hasClickAction
import androidx.compose.ui.test.hasContentDescription
import androidx.compose.ui.test.hasText
import androidx.compose.ui.test.isSelectable
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.compose.ui.test.onAllNodesWithText
import androidx.compose.ui.test.onRoot
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performScrollTo
import androidx.test.ext.junit.runners.AndroidJUnit4
import app.omapasswd.android.fake.FakeVaultClient
import app.omapasswd.ffi.ForkInfo
import app.omapasswd.ffi.IntegrityInfo
import app.omapasswd.ffi.ItemData
import app.omapasswd.ffi.VaultIntegrity
import com.github.takahirom.roborazzi.captureRoboImage
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode

/** Ajustes e o celular revogado (tarefa 7.4). */
@RunWith(AndroidJUnit4::class)
@GraphicsMode(GraphicsMode.Mode.NATIVE)
@Config(qualifiers = PHONE)
class SettingsTest {
    @get:Rule val compose = createComposeRule()
    private val app = AppHarness(compose)
    private val fake get() = app.fake

    private fun settings() {
        app.openVault()
        compose.onNode(hasText("Settings") and isSelectable()).performClick()
        compose.waitForIdle()
    }

    private fun open(row: String) {
        app.scrollClick(row)
    }

    @Test
    fun captura() {
        fake.seedAccount()
        settings()
        app.shows(fake.server.email)
        compose.onRoot().captureRoboImage("src/test/screenshots/settings_main_light.png")
    }

    @Test
    fun verOEmergencyKit() {
        fake.seedAccount()
        settings()
        open("Emergency Kit")
        app.type("Master password", "errada")
        app.click("Show")
        compose.onNode(hasText(fake.server.secretKey)).assertDoesNotExist()
        app.field("Master password").assertExists()
        app.type("Master password", fake.server.password)
        app.click("Show")
        app.shows(fake.server.url)
        app.shows(fake.server.email)
        app.shows(fake.server.secretKey)
        compose.onNode(hasContentDescription("Emergency Kit QR")).assertExists()
        // A senha nunca aparece.
        compose.onNode(hasText(fake.server.password, substring = true)).assertDoesNotExist()
    }

    @Test
    fun revogarUmDispositivo() {
        fake.seedAccount()
        settings()
        open("Devices")
        app.shows("Celular · this phone")
        app.clickIcon("Revoke Desktop")
        app.shows("Revoke Desktop?")
        app.click("It was lost or stolen")
        app.click("Revoke")
        app.shows("Desktop · revoked")
        app.shows("change the master password on the desktop")
        assertEquals(listOf("desktop-1"), fake.revokedDevices)
    }

    @Test
    fun integridadeComForkDetectado() {
        fake.seedAccount()
        val p = fake.vaultId("Pessoal")
        val f = fake.addVault("Família", shared = true)
        fake.integrityInfo = IntegrityInfo(
            false,
            listOf(
                VaultIntegrity(p, "Pessoal", "4821 0937", app.clock.millis(), false, ForkInfo(12u, 11u, "{\"prova\":1}"), true),
                VaultIntegrity(f, "Família", "7310 5521", null, true, null, false),
            ),
        )
        settings()
        app.shows("Fork detected: sync stopped")
        open("Integrity")
        app.shows("4821 0937")
        app.shows("The server showed this vault differently to two devices")
        app.shows("This device: 12 · other device: 11")
        app.click("Copy fork proof")
        assertEquals("{\"prova\":1}", app.clip.text)
        // O Família não é comparado há 30 dias.
        app.shows("7310 5521")
        app.shows("More than 30 days without comparing.")
        compose.onRoot().captureRoboImage("src/test/screenshots/integrity_fork_light.png")
    }

    @Test
    fun sairDaContaSemPendencias() {
        fake.seedAccount()
        app.bio.store(byteArrayOf(1, 2, 3))
        settings()
        open("Sign out of this phone")
        app.shows("The Secret Key, the copy of the vault")
        app.click("Sign out")
        app.shows("Use the Emergency Kit")
        assertNull(fake.account())
        assertFalse("a chave de biometria sumiu", app.bio.isEnrolled())
    }

    @Test
    fun sairDaContaComPendencias() {
        fake.seedAccount()
        fake.put(FakeVaultClient.blank(fake.vaultId("Pessoal"), "Ainda não enviado", ItemData.SecureNote).copy(pending = true))
        settings()
        open("Sign out of this phone")
        app.click("Sign out")
        app.shows("1 changes were not sent to the server yet and will be lost.")
        assertTrue(fake.account() != null)
        app.click("Sign out and lose them")
        app.shows("Use the Emergency Kit")
        assertNull(fake.account())
    }

    @Test
    fun celularRevogado() {
        fake.seedAccount()
        app.openVault()
        fake.revokeThisPhone()
        compose.waitForIdle()
        app.shows("This phone was removed from the account")
        compose.onNode(hasText("Pessoal")).assertDoesNotExist()
        app.click("Sign out of this phone")
        app.shows("Use the Emergency Kit")
        assertNull(fake.account())
    }

    @Test
    fun segundaContaNoCelular() {
        fake.seedAccount()
        settings()
        // Nenhuma opção de entrar em outra conta: para trocar, só saindo da atual.
        for (t in listOf("Add account", "Switch account", "Another account", "Sign in")) {
            assertEquals(t, 0, compose.onAllNodesWithText(t, substring = true, ignoreCase = true).fetchSemanticsNodes().size)
        }
        app.listed("Sign out of this phone")
    }
}
