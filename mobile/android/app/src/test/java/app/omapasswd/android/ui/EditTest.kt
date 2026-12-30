package app.omapasswd.android.ui

import androidx.compose.ui.test.assertIsSelected
import androidx.compose.ui.test.hasClickAction
import androidx.compose.ui.test.hasContentDescription
import androidx.compose.ui.test.hasText
import androidx.compose.ui.test.isSelectable
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.compose.ui.test.onRoot
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performTextReplacement
import androidx.test.ext.junit.runners.AndroidJUnit4
import app.omapasswd.ffi.ItemData
import app.omapasswd.ffi.WifiSecurity
import com.github.takahirom.roborazzi.captureRoboImage
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import androidx.compose.ui.test.junit4.StateRestorationTester
import app.omapasswd.android.fake.FakeVaultClient
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode

/** Criar e editar os seis tipos (tarefa 6.4). */
@RunWith(AndroidJUnit4::class)
@GraphicsMode(GraphicsMode.Mode.NATIVE)
@Config(qualifiers = PHONE)
class EditTest {
    @get:Rule val compose = createComposeRule()
    private val app = AppHarness(compose)
    private val fake get() = app.fake

    private fun newItem(kind: String, title: String) {
        app.clickIcon("New item")
        app.click(kind)
        app.type("Title", title)
    }

    private fun save() = app.click("Save")

    private inline fun <reified T : ItemData> saved(title: String): T =
        fake.allItems().single { it.title == title }.data as T

    @Test
    fun novoLoginComSenhaGerada() {
        app.openVault()
        newItem("Login", "Loja Online")
        app.type("Username", "ana@exemplo.com")
        app.clickIcon("Generate password")
        app.shows("Strength:")
        compose.onRoot().captureRoboImage("src/test/screenshots/edit_login_light.png")
        save()
        app.shows("Loja Online")
        val login = saved<ItemData.Login>("Loja Online")
        assertEquals(20, login.password.length)
        assertEquals("ana@exemplo.com", login.username)
    }

    @Test
    fun cartao() {
        app.openVault()
        newItem("Card", "Cartão da casa")
        app.type("Number", "4242424242424242")
        app.type("Expiry", "08/29")
        save()
        assertEquals("4242424242424242", saved<ItemData.Card>("Cartão da casa").card.number)
    }

    @Test
    fun notaSegura() {
        app.openVault()
        newItem("Secure note", "Respostas de segurança")
        app.type("Notes", "Nome do primeiro pet: Rex")
        save()
        saved<ItemData.SecureNote>("Respostas de segurança")
        assertEquals("Nome do primeiro pet: Rex", fake.allItems().single { it.title == "Respostas de segurança" }.notes)
    }

    @Test
    fun identidade() {
        app.openVault()
        newItem("Identity", "Ana Silva")
        app.type("Full name", "Ana Silva")
        app.type("CPF", "12345678900")
        save()
        assertEquals("12345678900", saved<ItemData.Identity>("Ana Silva").identity.cpf)
    }

    @Test
    fun redeWifi() {
        app.openVault()
        newItem("Wi-Fi network", "Wi-Fi da praia")
        app.type("Network", "Praia5G")
        app.click("WPA3")
        app.clickIcon("Generate password")
        save()
        val w = saved<ItemData.WifiNetwork>("Wi-Fi da praia")
        assertEquals("Praia5G", w.ssid)
        assertEquals(WifiSecurity.SAE, w.security)
        assertTrue(w.password.isNotEmpty())
    }

    @Test
    fun chaveSshGerada() {
        app.openVault()
        newItem("SSH key", "Homelab")
        app.type("Comment", "ana@celular")
        save()
        assertTrue(saved<ItemData.SshKey>("Homelab").publicKey.endsWith("ana@celular"))
    }

    @Test
    fun chaveSshImportadaComFrase() {
        app.openVault()
        newItem("SSH key", "Servidor antigo")
        app.click("Import")
        app.type("Private key", "-----BEGIN OPENSSH PRIVATE KEY-----\nENCRYPTED\n-----END OPENSSH PRIVATE KEY-----")
        save()
        app.type("Key passphrase", fake.sshPassphrase)
        save()
        saved<ItemData.SshKey>("Servidor antigo")
    }

    @Test
    fun editarMantemOQueNaoMudou() {
        fake.seedAccount()
        fake.login(fake.vaultId("Pessoal"), "Banco Exemplo", "ana.silva", "s3nha-do-banco", totp = TOTP, url = "https://banco.exemplo")
        app.openVault()
        app.click("Banco Exemplo")
        compose.onNode(hasContentDescription("Edit") and hasClickAction()).performClick()
        compose.waitForIdle()
        app.field("Username").performTextReplacement("ana.souza")
        save()
        val l = saved<ItemData.Login>("Banco Exemplo")
        assertEquals("ana.souza" to "s3nha-do-banco", l.username to l.password)
        assertEquals(TOTP, l.totp)
        assertEquals("https://banco.exemplo", l.urls.single().url)
    }

    @Test
    fun atalhoCodigo2faAbreALeitura() {
        app.openVault()
        app.clickIcon("New item")
        app.click("2FA code")
        app.shows("Scan 2FA QR")
    }

    @Test
    fun atalhoSenhaAbreOGerador() {
        app.openVault()
        app.clickIcon("New item")
        app.click("Password")
        compose.onNode(hasText("Generator") and isSelectable()).assertIsSelected()
    }

    @Test
    fun cofreSomenteLeituraNaoAparecePraCriar() {
        fake.seedAccount()
        fake.addVault("Trabalho", shared = true, readOnly = true)
        app.openVault()
        newItem("Login", "Novo")
        compose.onNode(hasText("Trabalho")).assertDoesNotExist()
    }

    private fun editNote(restore: StateRestorationTester? = null): Pair<String, String> {
        fake.seedAccount()
        val p = fake.vaultId("Pessoal")
        val id = fake.put(FakeVaultClient.blank(p, "Aviso", ItemData.SecureNote).copy(notes = "antes")).id
        app.openVault(restore)
        app.click("Aviso")
        app.clickIcon("Edit")
        app.field("Notes").performTextReplacement("digitado no celular")
        return p to id
    }

    @Test
    fun salvarUmItemApagadoEmOutroAparelhoOTrazDeVolta() {
        val (p, id) = editNote()
        fake.deleteElsewhere(p, id)
        compose.waitForIdle()
        save()
        app.shows("“Aviso” had been deleted on another device. Saving brought it back.")
        app.shows("digitado no celular")
        compose.onNode(hasText("is no longer in this vault", substring = true)).assertDoesNotExist()
        assertTrue(kotlinx.coroutines.runBlocking { fake.trash() }.isEmpty())
    }

    @Test
    fun salvarUmItemQueSaiuDoCofreMantemOTexto() {
        val restore = StateRestorationTester(compose)
        val (p, id) = editNote(restore)
        fake.moveElsewhere(p, id, fake.addVault("Trabalho"))
        compose.waitForIdle()
        save()
        app.shows("This item is no longer in this vault.")
        app.shows("digitado no celular")
        restore.emulateSavedInstanceStateRestore()
        compose.waitForIdle()
        app.shows("This item is no longer in this vault.")
        app.shows("digitado no celular")
    }
}
