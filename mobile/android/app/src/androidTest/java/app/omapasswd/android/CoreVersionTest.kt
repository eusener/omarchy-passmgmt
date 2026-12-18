package app.omapasswd.android

import androidx.test.ext.junit.runners.AndroidJUnit4
import app.omapasswd.ffi.coreVersion
import app.omapasswd.ffi.echoAfter
import kotlinx.coroutines.runBlocking
import org.junit.Assert.assertEquals
import org.junit.Test
import org.junit.runner.RunWith

/** Carrega a biblioteca nativa do Rust no aparelho e confere a versão (tarefa 1.3). */
@RunWith(AndroidJUnit4::class)
class CoreVersionTest {
    @Test
    fun versaoVemDoRust() {
        assertEquals(BuildConfig.VERSION_NAME, coreVersion())
    }

    @Test
    fun metodoAssincronoDoRust() = runBlocking {
        assertEquals("oi", echoAfter(10u, "oi"))
    }
}
