package app.omapasswd.android.ui

import androidx.compose.ui.test.hasClickAction
import androidx.compose.ui.test.hasContentDescription
import androidx.compose.ui.test.hasText
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.compose.ui.test.onRoot
import androidx.compose.ui.test.performClick
import androidx.test.ext.junit.runners.AndroidJUnit4
import app.omapasswd.ffi.Permission
import com.github.takahirom.roborazzi.captureRoboImage
import org.junit.Assert.assertEquals
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode

/** Os cenários de "Compartilhar cofre no celular" (tarefa 7.3). */
@RunWith(AndroidJUnit4::class)
@GraphicsMode(GraphicsMode.Mode.NATIVE)
@Config(qualifiers = PHONE)
class ShareTest {
    @get:Rule val compose = createComposeRule()
    private val app = AppHarness(compose)
    private val fake get() = app.fake

    private fun menu() {
        compose.onNode(hasContentDescription("Switch vault") and hasClickAction()).performClick()
        compose.waitForIdle()
    }

    private fun share(vault: String) {
        menu()
        // O item do menu, não o título do cofre aberto.
        compose.onNode(hasText(vault) and hasClickAction() and !hasContentDescription("Switch vault")).performClick()
        compose.waitForIdle()
        menu()
        app.click("Share this vault")
    }

    @Test
    fun convidarParaOFamilia() {
        fake.seedAccount()
        fake.addVault("Família", shared = true)
        fake.users["joao@exemplo.com"] = "SHA256:joao-chave"
        app.openVault()
        share("Família")
        app.type("Email", "joao@exemplo.com")
        app.click("Edit")
        app.click("Invite")
        app.shows("Confirm the key of joao@exemplo.com")
        app.shows("SHA256:joao-chave")
        app.click("It matches, invite")
        app.shows("joao@exemplo.com · invitation sent")
        app.shows("joao@exemplo.com sees the vault after accepting the invitation.")
        val joao = fake.membersOf(fake.vaultId("Família")).single { it.email == "joao@exemplo.com" }
        assertEquals(Permission.WRITE, joao.permission)
        compose.onRoot().captureRoboImage("src/test/screenshots/share_invited_light.png")
    }

    @Test
    fun cofreEmQueSoLe() {
        fake.seedAccount()
        fake.addVault("Trabalho", shared = true, readOnly = true)
        app.openVault()
        share("Trabalho")
        app.shows("You can only view this vault.")
        app.shows("carla@empresa.exemplo")
        compose.onNode(hasText("Invite")).assertDoesNotExist()
        compose.onNode(hasText("Change")).assertDoesNotExist()
    }

    @Test
    fun cofrePessoal() {
        fake.seedAccount()
        app.openVault()
        share("Pessoal")
        app.shows("Pessoal · only you")
        app.shows("When you invite someone, this vault becomes shared.")
        app.listed("Invite")
    }

    @Test
    fun chaveDoConvidadoMudou() {
        fake.seedAccount()
        fake.users["joao@exemplo.com"] = "SHA256:joao-chave"
        fake.keyChanged += "joao@exemplo.com"
        app.openVault()
        share("Pessoal")
        app.type("Email", "joao@exemplo.com")
        app.click("Invite")
        app.shows("The key of joao@exemplo.com changed since you verified it.")
        assertEquals(1, fake.membersOf(fake.vaultId("Pessoal")).size)
    }

    @Test
    fun aceitarUmConviteRecebido() {
        fake.seedAccount()
        fake.incomingShare("Viagem", "lia@exemplo.com", "SHA256:lia")
        app.openVault()
        menu()
        app.click("Invitations received (1)")
        app.shows("lia@exemplo.com invited you to “Viagem”")
        app.click("Accept")
        app.shows("You now see “Viagem”.")
    }
}
