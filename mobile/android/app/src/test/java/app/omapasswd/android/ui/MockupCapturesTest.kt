package app.omapasswd.android.ui

import android.content.Context
import androidx.annotation.StringRes
import androidx.compose.ui.test.hasClickAction
import androidx.compose.ui.test.hasContentDescription
import androidx.compose.ui.test.hasText
import androidx.compose.ui.test.isSelectable
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.compose.ui.test.onRoot
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performScrollTo
import androidx.test.core.app.ApplicationProvider
import app.omapasswd.android.R
import app.omapasswd.android.fake.FakeVaultClient
import app.omapasswd.ffi.ItemData
import app.omapasswd.ffi.Permission
import app.omapasswd.ffi.WifiSecurity
import com.github.takahirom.roborazzi.captureRoboImage
import org.junit.Rule
import org.junit.Test
import org.junit.rules.ExternalResource
import org.junit.rules.RuleChain
import org.junit.rules.TestRule
import org.junit.runner.RunWith
import org.robolectric.ParameterizedRobolectricTestRunner
import org.robolectric.RuntimeEnvironment
import org.robolectric.annotation.GraphicsMode

/**
 * As capturas de cada tela do critério de sucesso, em claro e escuro e em
 * pt-BR e inglês, para comparar com os mockups (tarefa 8.3, D15). O cofre e o
 * item também saem no tablet. Ficam em `src/test/screenshots/mockup/`, e a
 * tabela em `docs/mockups.md` as põe ao lado dos nomes das telas no mockup.
 */
@RunWith(ParameterizedRobolectricTestRunner::class)
@GraphicsMode(GraphicsMode.Mode.NATIVE)
class MockupCapturesTest(private val theme: String, private val lang: String) {
    companion object {
        @JvmStatic
        @ParameterizedRobolectricTestRunner.Parameters(name = "{0}_{1}")
        fun variants() = listOf("light", "dark").flatMap { t -> listOf("pt", "en").map { l -> arrayOf(t, l) } }
    }

    private val compose = createComposeRule()
    private val app = AppHarness(compose)
    private val fake get() = app.fake
    private var profile = PHONE

    /** O idioma e o tamanho de tela entram antes de a activity do teste abrir. */
    private val qualifiers = object : ExternalResource() {
        override fun before() {
            RuntimeEnvironment.setQualifiers((if (lang == "pt") "pt-rBR-" else "en-rUS-") + profile)
        }
    }

    @get:Rule val rules: TestRule = RuleChain.outerRule(qualifiers).around(compose)

    private fun s(@StringRes id: Int) = ApplicationProvider.getApplicationContext<Context>().getString(id)

    private fun capture(screen: String) {
        compose.waitForIdle()
        compose.onRoot().captureRoboImage("src/test/screenshots/mockup/${screen}_${theme}_$lang.png")
    }

    private fun tab(@StringRes id: Int) {
        compose.onNode(hasText(s(id)) and isSelectable()).performClick()
        compose.waitForIdle()
    }

    private fun clickIcon(@StringRes id: Int) = app.clickIcon(s(id))

    /** O cofre dos mockups: Pessoal com alguns logins e um Wi-Fi, e Família compartilhado. */
    private fun seed(): String {
        app.dark = theme == "dark"
        fake.random = java.util.Random(7)
        fake.seedAccount()
        val p = fake.vaultId("Pessoal")
        fake.login(p, "Banco Exemplo", "ana.silva", "Mesma-Senha-Forte-123", totp = "otpauth://totp/Banco:ana?secret=JBSWY3DPEHPK3PXP&issuer=Banco", url = "https://banco.exemplo")
        fake.login(p, "E-mail pessoal", "ana@exemplo.com", "outra-senha-longa-e-boa")
        fake.login(p, "Portal da prefeitura", "ana.silva", "Mesma-Senha-Forte-123")
        fake.login(p, "Loja Online", "ana@exemplo.com", "loja123")
        fake.put(FakeVaultClient.blank(p, "Wi-Fi Casa", ItemData.WifiNetwork("CasaNet", WifiSecurity.WPA_PSK, "senha-do-wifi", false)))
        val f = fake.addVault("Família", shared = true)
        fake.addMember(f, "joao@exemplo.com", Permission.WRITE)
        fake.login(f, "Streaming da família", "familia@exemplo.com", "senha-da-familia")
        return p
    }

    @Test
    fun entrar() {
        app.dark = theme == "dark"
        app.show()
        capture("entrar")
    }

    @Test
    fun destravar() {
        seed()
        app.show()
        capture("destravar")
    }

    @Test
    fun cofre() {
        seed()
        app.openVault()
        capture("cofre")
    }

    @Test
    fun item() {
        seed()
        app.openVault()
        app.click("Banco Exemplo")
        capture("item")
    }

    @Test
    fun edicao() {
        seed()
        app.openVault()
        app.click("Banco Exemplo")
        clickIcon(R.string.action_edit)
        capture("edicao")
    }

    @Test
    fun anexos() {
        val p = seed()
        val item = fake.allItems().single { it.title == "Banco Exemplo" }
        kotlinx.coroutines.runBlocking {
            fake.unlock(fake.server.password)
            fake.addAttachment(p, item.id, "contrato.pdf", fake.openFd(ByteArray(3 * 1024 * 1024)))
        }
        app.openVault()
        app.click("Banco Exemplo")
        compose.onNode(hasText("contrato.pdf", substring = true)).performScrollTo()
        capture("anexos")
    }

    @Test
    fun gerador() {
        seed()
        app.openVault()
        tab(R.string.nav_generator)
        capture("gerador")
    }

    @Test
    fun seguranca() {
        seed()
        app.openVault()
        tab(R.string.nav_security)
        app.click(s(R.string.sec_reused))
        capture("seguranca")
    }

    @Test
    fun compartilhar() {
        seed()
        app.openVault()
        clickIcon(R.string.vault_switch)
        compose.onNode(hasText("Família") and hasClickAction() and !hasContentDescription(s(R.string.vault_switch))).performClick()
        compose.waitForIdle()
        clickIcon(R.string.vault_switch)
        app.click(s(R.string.share_menu))
        capture("compartilhar")
    }

    @Test
    fun ajustes() {
        seed()
        app.openVault()
        tab(R.string.nav_settings)
        capture("ajustes")
    }

    @Test
    fun qr2fa() {
        seed()
        app.openVault()
        clickIcon(R.string.new_item)
        app.click(s(R.string.kind_totp))
        app.qr = "otpauth://totp/LojaOnline:ana@exemplo.com?secret=JBSWY3DPEHPK3PXP&issuer=LojaOnline"
        app.click("Simulate QR")
        capture("qr2fa")
    }

    @Test
    fun tabletCofreEItem() {
        profile = TABLET
        // O perfil muda depois do `before()`: aplica de novo.
        RuntimeEnvironment.setQualifiers((if (lang == "pt") "pt-rBR-" else "en-rUS-") + TABLET)
        seed()
        app.openVault()
        capture("tablet_cofre")
        app.click("Banco Exemplo")
        capture("tablet_item")
    }
}
