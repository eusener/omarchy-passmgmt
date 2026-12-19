package app.omapasswd.android.lock

import app.omapasswd.android.fake.FakeVaultClient
import app.omapasswd.android.fake.TestClock
import app.omapasswd.android.platform.MemoryPrefs
import java.io.File
import java.nio.file.Files
import java.time.Duration
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.runBlocking
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Test

/** Os gatilhos de bloqueio e a saída esperada, com relógio falso (tarefa 5.4, D5). */
class AutoLockTest {
    private val clock = TestClock()
    private val fake = FakeVaultClient(clock)
    private val open: File = Files.createTempDirectory("open").toFile()
    private val lock = AutoLock(fake, LockSettings(MemoryPrefs()), clock, CoroutineScope(Dispatchers.Unconfined), open)

    private val unlocked get() = runBlocking { fake.isUnlocked() }

    @Before
    fun setUp() {
        fake.seedAccount()
        runBlocking { fake.unlock(fake.server.password) }
        File(open, "anexo.pdf").writeText("decifrado")
        lock.unlocked()
    }

    private fun minutes(m: Long) = clock.advance(Duration.ofMinutes(m))

    @Test
    fun inatividadeDeDezMinutosPorPadrao() {
        minutes(9)
        lock.tick()
        assertTrue(unlocked)
        lock.touched()
        minutes(9)
        lock.tick()
        assertTrue("o toque recomeçou a contagem", unlocked)
        minutes(1)
        lock.tick()
        assertFalse(unlocked)
        assertEquals(LockReason.Inactivity, lock.reason.value)
    }

    @Test
    fun sairDoAppTravaEApagaOsAnexosDecifrados() {
        lock.left()
        assertFalse(unlocked)
        assertEquals(LockReason.Left, lock.reason.value)
        assertFalse(open.exists())
    }

    @Test
    fun gatilhoDesligado() {
        lock.settings.onLeave = false
        lock.left()
        minutes(2)
        lock.returned()
        assertTrue(unlocked)
        assertTrue(File(open, "anexo.pdf").exists())
    }

    @Test
    fun telaApagada() {
        lock.screenOff()
        assertFalse(unlocked)
        assertEquals(LockReason.ScreenOff, lock.reason.value)
    }

    @Test
    fun telaApagadaDesligada() {
        lock.settings.onScreenOff = false
        lock.screenOff()
        assertTrue(unlocked)
    }

    @Test
    fun seletorDeArquivosNaoTrava() {
        lock.expectExit()
        lock.left()
        assertTrue(unlocked)
        // Voltou com o arquivo: a marca acaba, e sair de novo trava.
        lock.returned()
        lock.left()
        assertFalse(unlocked)
    }

    @Test
    fun aMarcaDeSaidaEsperadaExpiraEmCincoMinutos() {
        lock.expectExit()
        minutes(5)
        lock.left()
        assertFalse(unlocked)
    }

    @Test
    fun aTelaApagadaTravaMesmoComSaidaEsperada() {
        lock.expectExit()
        lock.screenOff()
        assertFalse(unlocked)
    }

    @Test
    fun botaoTravar() {
        lock.button()
        assertFalse(unlocked)
        assertEquals(LockReason.Button, lock.reason.value)
        runBlocking { fake.unlock(fake.server.password) }
        lock.unlocked()
        assertNull(lock.reason.value)
    }
}
