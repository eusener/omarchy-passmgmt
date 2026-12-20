package app.omapasswd.android.ui

import android.os.ParcelFileDescriptor
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.test.ext.junit.runners.AndroidJUnit4
import app.omapasswd.android.data.PickedFile
import app.omapasswd.android.platform.FilePicker
import java.io.File
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.annotation.Config

/** O arquivo grande demais é recusado antes de ser lido (tarefa 6.6). */
@RunWith(AndroidJUnit4::class)
@Config(qualifiers = PHONE)
class AttachTest {
    @get:Rule val compose = createComposeRule()
    private val app = AppHarness(compose)

    @Test
    fun arquivoGrandeDemais() {
        var opened = false
        var left = 0
        app.picker = object : FilePicker {
            override fun pick(onPicked: (PickedFile) -> Unit) {
                left++
                onPicked(PickedFile("video.mp4", 80L * 1024 * 1024) { opened = true; error("não devia abrir") })
            }
            override fun create(name: String, mime: String, onTarget: (ParcelFileDescriptor) -> Unit) = Unit
            override fun openWith(file: File, mime: String) = true
        }
        app.fake.seedAccount()
        app.fake.login(app.fake.vaultId("Pessoal"), "Identidade", "ana", "s3nha")
        app.openVault()
        app.click("Identidade")
        app.click("Attach file")
        app.shows("Attachments can have up to 50 MB.")
        assertEquals(false, opened)
        assertTrue(app.fake.allItems().single().attachments.isEmpty())
        assertEquals(1, left)
    }
}
