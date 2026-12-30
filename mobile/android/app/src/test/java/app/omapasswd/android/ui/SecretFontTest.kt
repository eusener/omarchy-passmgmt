package app.omapasswd.android.ui

import kotlinx.coroutines.runBlocking
import androidx.compose.ui.semantics.SemanticsActions
import androidx.compose.ui.test.SemanticsMatcher
import androidx.compose.ui.test.hasText
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.compose.ui.text.TextLayoutResult
import androidx.test.ext.junit.runners.AndroidJUnit4
import app.omapasswd.android.fake.FakeVaultClient
import app.omapasswd.android.ui.theme.RobotoMono
import app.omapasswd.ffi.ItemData
import org.junit.Assert.assertEquals
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.annotation.Config

/** Segredos, códigos e chaves sempre na fonte mono embutida (D2). */
@RunWith(AndroidJUnit4::class)
@Config(qualifiers = PHONE)
class SecretFontTest {
    @get:Rule val compose = createComposeRule()
    private val app = AppHarness(compose)
    private val fake get() = app.fake

    /** O texto existe na tela, e todo lugar que o mostra usa a fonte mono. */
    private fun mono(text: String) {
        val found = compose.onAllNodes(hasText(text, substring = true) and SemanticsMatcher.keyIsDefined(SemanticsActions.GetTextLayoutResult), useUnmergedTree = true)
            .fetchSemanticsNodes()
        assertEquals("$text: ${found.size} vezes", true, found.isNotEmpty())
        found.forEach { n ->
            val out = mutableListOf<TextLayoutResult>()
            n.config[SemanticsActions.GetTextLayoutResult].action!!(out)
            assertEquals(text, RobotoMono, out.single().layoutInput.style.fontFamily)
        }
    }

    private fun open(name: String) = SCENES.single { it.name == name }.open(app)

    @Test
    fun senhaECodigoNoItem() {
        open("item")
        app.clickIcon("Show password")
        mono("Mesma-Senha-Forte-123")
        val code = runBlocking { fake.totpCode("otpauth://totp/Banco:ana?secret=JBSWY3DPEHPK3PXP&issuer=Banco").code }
        mono(code.chunked(3).joinToString(" "))
    }

    @Test
    fun chaveSsh() {
        fake.seedAccount()
        fake.put(FakeVaultClient.blank(fake.vaultId("Pessoal"), "Homelab", ItemData.SshKey("PRIVADA", "ssh-ed25519 AAAAteste ana@note", "SHA256:abc")))
        app.openVault()
        app.click("Homelab")
        mono("ssh-ed25519 AAAAteste")
        mono("SHA256:abc")
    }

    @Test
    fun codigosDeIntegridade() {
        open("integrity")
        mono("4821 0937")
    }

    @Test
    fun gerador() {
        open("generator")
        app.click("Copy")
        mono(app.clip.text!!)
    }

    @Test
    fun secretKeyDoKit() {
        open("kit")
        mono(fake.server.secretKey)
    }

    @Test
    fun impressaoDigital() {
        open("fingerprint")
        mono(fake.server.fingerprint)
    }
}
