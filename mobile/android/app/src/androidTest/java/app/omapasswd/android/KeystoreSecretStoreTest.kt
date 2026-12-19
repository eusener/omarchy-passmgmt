package app.omapasswd.android

import androidx.test.ext.junit.runners.AndroidJUnit4
import app.omapasswd.android.platform.KeystoreSecretStore
import app.omapasswd.ffi.FfiException
import org.junit.After
import org.junit.Assert.assertArrayEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertThrows
import org.junit.Test
import org.junit.runner.RunWith

/** A selagem do `device.json` com o Keystore de verdade (tarefa 4.3). Exige bloqueio de tela no emulador. */
@RunWith(AndroidJUnit4::class)
class KeystoreSecretStoreTest {
    private val store = KeystoreSecretStore("omapasswd-test")

    @After
    fun cleanup() = store.deleteKey()

    @Test
    fun selaEAbre() {
        val plain = """{"account_id":"conta-1"}""".toByteArray()
        val sealed = store.seal(plain)
        assertFalse(sealed.copyOfRange(13, sealed.size).contentEquals(plain))
        assertArrayEquals(plain, store.open(sealed))
        // Cada selagem usa um IV novo.
        assertFalse(sealed.contentEquals(store.seal(plain)))
    }

    @Test
    fun chaveApagadaDeixaASelagemIlegivel() {
        val sealed = store.seal(byteArrayOf(1, 2, 3))
        store.deleteKey()
        assertThrows(FfiException.Store::class.java) { store.open(sealed) }
    }

    @Test
    fun selagemAdulteradaFalha() {
        val sealed = store.seal(byteArrayOf(1, 2, 3))
        sealed[sealed.size - 1] = (sealed.last() + 1).toByte()
        assertThrows(FfiException.Store::class.java) { store.open(sealed) }
    }
}
