package app.omapasswd.android.ui

import androidx.compose.ui.test.hasClickAction
import androidx.compose.ui.test.hasContentDescription
import androidx.compose.ui.test.hasText
import androidx.compose.ui.test.performClick
import app.omapasswd.android.R
import app.omapasswd.android.fake.FakeVaultClient
import app.omapasswd.android.ui.components.Relief
import app.omapasswd.ffi.ForkInfo
import app.omapasswd.ffi.IntegrityInfo
import app.omapasswd.ffi.ItemData
import app.omapasswd.ffi.Permission
import app.omapasswd.ffi.VaultIntegrity
import app.omapasswd.ffi.WifiSecurity
import kotlinx.coroutines.runBlocking

/**
 * Uma tela do app e como chegar a ela. A lista em [SCENES] é a de `telas.md`:
 * os testes de força do fundo, largura e fonte grande percorrem todas.
 */
class Scene(
    val name: String,
    /** A força do fundo, nas telas com o cofre aberto. */
    val relief: Relief?,
    /** A largura máxima do conteúdo no tablet, em dp; nulo quando não há limite. */
    val maxWidth: Int?,
    /** A última ação da tela, que precisa ser alcançada com fonte grande. */
    val last: Int?,
    val open: AppHarness.() -> Unit,
) {
    override fun toString() = name
}

/** O cofre dos mockups, com itens de contextos variados e um cofre compartilhado. */
fun AppHarness.seed(): String {
    fake.random = java.util.Random(7)
    fake.seedAccount()
    val p = fake.vaultId("Pessoal")
    fake.login(p, "Banco Exemplo", "ana.silva", "Mesma-Senha-Forte-123", totp = "otpauth://totp/Banco:ana?secret=JBSWY3DPEHPK3PXP&issuer=Banco", url = "https://banco.exemplo")
    fake.login(p, "E-mail pessoal", "ana@exemplo.com", "outra-senha-longa-e-boa")
    fake.login(p, "GitHub", "ana-silva", "senha-do-github-bem-longa")
    fake.login(p, "Portal da prefeitura", "ana.silva", "Mesma-Senha-Forte-123")
    fake.login(p, "Loja Online", "ana@exemplo.com", "loja123")
    fake.put(FakeVaultClient.blank(p, "Wi-Fi Casa", ItemData.WifiNetwork("CasaNet", WifiSecurity.WPA_PSK, "senha-do-wifi", false)))
    val f = fake.addVault("Família", shared = true)
    fake.addMember(f, "joao@exemplo.com", Permission.WRITE)
    fake.login(f, "Streaming da família", "familia@exemplo.com", "senha-da-familia")
    return p
}

private fun AppHarness.vault() {
    seed()
    openVault()
}

private fun AppHarness.item() {
    vault()
    reach("Banco Exemplo")
}

private fun AppHarness.newItem(kind: Int) {
    vault()
    clickIcon(s(R.string.new_item))
    reach(s(kind))
}

private fun AppHarness.settings(row: Int) {
    vault()
    tab(R.string.nav_settings)
    reach(s(row))
}

private fun AppHarness.kit() {
    show()
    reach(s(R.string.enter_with_kit))
    reach(s(R.string.kit_scan))
    qr = fake.kitQr()
    reach("Simulate QR")
}

private fun AppHarness.invite() {
    show()
    reach(s(R.string.enter_with_invite))
    type(s(R.string.field_server), fake.server.url)
    type(s(R.string.field_invite), fake.server.invite)
    type(s(R.string.field_email), "bia@exemplo.com")
    reach(s(R.string.action_continue))
    reach(s(R.string.fingerprint_match))
}

private fun entry(name: String, last: Int, open: AppHarness.() -> Unit) = Scene(name, null, 560, last, open)

private fun inside(name: String, last: Int?, relief: Relief = Relief.REST, maxWidth: Int? = 640, open: AppHarness.() -> Unit) =
    Scene(name, relief, maxWidth, last, open)

val SCENES = listOf(
    entry("welcome", R.string.enter_with_invite) { show() },
    entry("kit_form", R.string.action_continue) {
        show()
        reach(s(R.string.enter_with_kit))
    },
    entry("invite_form", R.string.action_continue) {
        show()
        reach(s(R.string.enter_with_invite))
    },
    entry("scan_pair", R.string.qr_type_instead) {
        show()
        reach(s(R.string.enter_with_qr))
    },
    entry("pair_confirm", R.string.pair_confirm_no) {
        show()
        reach(s(R.string.enter_with_qr))
        qr = fake.server.pairQr
        reach("Simulate QR")
    },
    entry("fingerprint", R.string.fingerprint_mismatch) { kit() },
    entry("password", R.string.enter_action) {
        kit()
        reach(s(R.string.fingerprint_match))
    },
    entry("new_password", R.string.register_action) { invite() },
    entry("new_account_kit", R.string.newkit_done) {
        invite()
        type(s(R.string.password_new), "uma senha nova longa")
        type(s(R.string.password_repeat), "uma senha nova longa")
        reach(s(R.string.register_action))
    },
    entry("no_screen_lock", R.string.no_lock_open_settings) {
        secure = false
        show()
    },
    entry("screen_lock_removed", R.string.lock_removed_enter) {
        secure = false
        fake.seedAccount()
        show()
    },
    entry("revoked", R.string.settings_sign_out) {
        vault()
        fake.revokeThisPhone()
        compose.waitForIdle()
    },
    entry("locked", R.string.unlock_action) {
        fake.seedAccount()
        show()
    },
    inside("vault", null, maxWidth = null) { vault() },
    inside("vault_empty", null, maxWidth = null) {
        fake.seedAccount()
        openVault()
    },
    inside("new_item", null, maxWidth = null) {
        vault()
        clickIcon(s(R.string.new_item))
    },
    inside("item", R.string.attach_file, Relief.FOCUS) { item() },
    inside("edit_login", null) {
        item()
        clickIcon(s(R.string.action_edit))
    },
    inside("edit_error", null) {
        newItem(R.string.kind_login)
        reach(s(R.string.action_save))
        compose.onNode(hasText(s(R.string.field_title)) and hasClickAction()).performClick()
        compose.waitForIdle()
    },
    inside("edit_card", null) { newItem(R.string.kind_card) },
    inside("edit_identity", null) { newItem(R.string.kind_identity) },
    inside("edit_wifi", null) { newItem(R.string.kind_wifi) },
    inside("edit_ssh", null) { newItem(R.string.kind_ssh) },
    inside("generator", R.string.gen_save_login, Relief.FOCUS) {
        vault()
        tab(R.string.nav_generator)
    },
    inside("generator_phrase", R.string.gen_save_login, Relief.FOCUS) {
        vault()
        tab(R.string.nav_generator)
        reach(s(R.string.gen_phrase))
    },
    inside("security", null, Relief.FOCUS) {
        vault()
        tab(R.string.nav_security)
        reach(s(R.string.sec_reused))
    },
    inside("security_breach_off", null, Relief.FOCUS) {
        prefs.putBoolean("watchtower.breach_check", false)
        vault()
        tab(R.string.nav_security)
    },
    inside("settings", R.string.settings_sign_out) {
        vault()
        tab(R.string.nav_settings)
    },
    inside("trash", R.string.action_restore) {
        val p = seed()
        val id = fake.allItems().single { it.title == "Loja Online" }.id
        runBlocking {
            fake.unlock(fake.server.password)
            fake.deleteItem(p, id)
        }
        openVault()
        tab(R.string.nav_settings)
        reach(s(R.string.settings_trash))
    },
    inside("devices", null) { settings(R.string.settings_devices) },
    inside("kit", null) {
        settings(R.string.settings_kit)
        type(s(R.string.password_field), fake.server.password)
        reach(s(R.string.kit_show))
    },
    inside("integrity", null) {
        seed()
        fake.integrityInfo = IntegrityInfo(
            false,
            listOf(
                VaultIntegrity(fake.vaultId("Pessoal"), "Pessoal", "4821 0937", clock.millis(), false, ForkInfo(12u, 11u, "{}"), true),
                VaultIntegrity(fake.vaultId("Família"), "Família", "7310 5521", null, true, null, false),
            ),
        )
        openVault()
        tab(R.string.nav_settings)
        reach(s(R.string.settings_integrity))
    },
    inside("sign_out", R.string.action_cancel) { settings(R.string.settings_sign_out) },
    inside("share", null) {
        vault()
        clickIcon(s(R.string.vault_switch))
        compose.onNode(hasText("Família") and hasClickAction() and !hasContentDescription(s(R.string.vault_switch))).performClick()
        compose.waitForIdle()
        clickIcon(s(R.string.vault_switch))
        reach(s(R.string.share_menu))
    },
    inside("invites", R.string.invites_accept) {
        seed()
        fake.incomingShare("Viagem", "lia@exemplo.com", "SHA256:lia")
        openVault()
        clickIcon(s(R.string.vault_switch))
        reach(s(R.string.invites_menu, 1))
    },
    inside("scan_2fa", R.string.qr_type_instead) { newItem(R.string.kind_totp) },
    inside("scan_2fa_found", null) {
        newItem(R.string.kind_totp)
        qr = "otpauth://totp/LojaOnline:ana@exemplo.com?secret=JBSWY3DPEHPK3PXP&issuer=LojaOnline"
        reach("Simulate QR")
    },
)

/** As telas que só este catálogo captura, em claro e escuro. */
val CAPTURED = setOf(
    "revoked", "vault_empty", "new_item", "edit_error", "security_breach_off", "trash", "devices", "kit", "sign_out", "invites",
)
