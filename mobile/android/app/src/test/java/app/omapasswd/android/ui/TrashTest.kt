package app.omapasswd.android.ui

import androidx.compose.ui.test.hasClickAction
import androidx.compose.ui.test.hasContentDescription
import androidx.compose.ui.test.hasText
import androidx.compose.ui.test.isSelectable
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.compose.ui.test.performClick
import androidx.test.ext.junit.runners.AndroidJUnit4
import java.time.Duration
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.annotation.Config

/** Apagar com "Desfazer" e restaurar pela Lixeira (tarefa 6.5). */
@RunWith(AndroidJUnit4::class)
@Config(qualifiers = PHONE)
class TrashTest {
    @get:Rule val compose = createComposeRule()
    private val app = AppHarness(compose)

    private fun delete(title: String) {
        app.click(title)
        compose.onNode(hasContentDescription("More options") and hasClickAction()).performClick()
        compose.waitForIdle()
        app.click("Delete")
    }

    @Test
    fun apagaDesfazApagaERestauraPelaLixeira() {
        app.fake.seedAccount()
        app.fake.login(app.fake.vaultId("Pessoal"), "Banco Exemplo", "ana.silva", "s3nha")
        app.openVault()
        delete("Banco Exemplo")
        app.shows("“Banco Exemplo” moved to the trash.")
        compose.onNode(hasText("Banco Exemplo") and hasClickAction()).assertDoesNotExist()
        app.click("Undo")
        app.listed("Banco Exemplo")

        delete("Banco Exemplo")
        app.clock.advance(Duration.ofDays(10))
        compose.onNode(hasText("Settings") and isSelectable()).performClick()
        compose.waitForIdle()
        app.scrollClick("Trash")
        app.shows("Restore")
        app.click("Restore")
        app.shows("“Banco Exemplo” is back in its vault.")
        app.clickIcon("Back")
        compose.onNode(hasText("Vault") and isSelectable()).performClick()
        compose.waitForIdle()
        app.listed("Banco Exemplo")
    }
}
