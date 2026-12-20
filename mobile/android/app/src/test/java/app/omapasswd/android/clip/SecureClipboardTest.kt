package app.omapasswd.android.clip

import app.omapasswd.android.fake.FakeClipboard
import app.omapasswd.android.fake.TestClock
import app.omapasswd.android.platform.MemoryPrefs
import java.time.Duration
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

/** Cada cenário de "Área de transferência no celular", com relógio falso (tarefa 6.2, D7). */
class SecureClipboardTest {
    private val clock = TestClock()
    private val port = FakeClipboard()
    private val clip = SecureClipboard(port, clock, MemoryPrefs(), port)

    private fun pass(secs: Long) = clock.advance(Duration.ofSeconds(secs))

    @Test
    fun marcaComoSensivelEAgendaNoTempoConfigurado() {
        assertEquals(90, clip.copy("Senha", "s3nha"))
        assertTrue(port.sensitive)
        assertEquals(listOf(90_000L), port.scheduled)
        clip.timeoutSecs = 30
        clip.copy("Senha", "outra")
        assertEquals(listOf(90_000L, 30_000L), port.scheduled)
    }

    @Test
    fun limpezaComOAppAberto() {
        clip.copy("Senha", "s3nha")
        pass(89)
        clip.clearIfDue()
        assertEquals("ainda no tempo", "s3nha", port.text)
        pass(1)
        clip.clearIfDue()
        assertNull(port.text)
    }

    @Test
    fun limpezaDepoisDeVoltar() {
        clip.copy("Senha", "s3nha")
        // O worker não conseguiu rodar enquanto o app estava fora.
        pass(300)
        clip.onForeground()
        assertNull(port.text)
    }

    @Test
    fun usuarioCopiouOutraCoisaNoApp() {
        clip.copy("Senha", "s3nha")
        port.copyFromOtherApp("endereço da festa")
        pass(90)
        clip.onForeground()
        assertEquals("endereço da festa", port.text)
    }

    @Test
    fun usuarioCopiouOutraCoisaEmSegundoPlano() {
        clip.copy("Senha", "s3nha")
        port.copyFromOtherApp("endereço da festa")
        port.background = true
        pass(90)
        clip.clearIfDue()
        assertEquals("endereço da festa", port.text)
    }

    @Test
    fun emSegundoPlanoSemOutraCopiaLimpa() {
        clip.copy("Senha", "s3nha")
        port.background = true
        pass(90)
        clip.clearIfDue()
        assertNull(port.text)
    }

    @Test
    fun voltarAntesDoTempoNaoLimpa() {
        clip.copy("Senha", "s3nha")
        pass(10)
        clip.onForeground()
        assertEquals("s3nha", port.text)
    }
}
