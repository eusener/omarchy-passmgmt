package app.omapasswd.android

import android.content.ClipDescription
import android.content.ClipboardManager
import androidx.test.core.app.ActivityScenario
import androidx.test.ext.junit.runners.AndroidJUnit4
import app.omapasswd.android.clip.AndroidClipboardPort
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith

/** A cópia sai marcada como sensível e some ao limpar (tarefa 6.2). */
@RunWith(AndroidJUnit4::class)
class ClipboardSensitiveTest {
    @Test
    fun copiaMarcadaComoSensivel() {
        // Só o app em primeiro plano lê a área de transferência.
        ActivityScenario.launch(MainActivity::class.java).use { scenario ->
            // O Android só deixa ler com a janela em foco.
            val deadline = System.currentTimeMillis() + 10_000
            var focused = false
            while (!focused && System.currentTimeMillis() < deadline) {
                scenario.onActivity { focused = it.hasWindowFocus() }
                if (!focused) Thread.sleep(100)
            }
            assertTrue("a janela não ganhou foco", focused)
            scenario.onActivity { activity ->
                val port = AndroidClipboardPort(activity)
                port.setSensitive("Senha", "s3nha-do-banco")
                val clip = activity.getSystemService(ClipboardManager::class.java).primaryClip!!
                assertTrue(clip.description.extras!!.getBoolean(ClipDescription.EXTRA_IS_SENSITIVE))
                assertEquals("Senha", clip.description.label)
                assertEquals("s3nha-do-banco", port.read())
                port.clear()
                assertNull(port.read())
            }
        }
    }
}
