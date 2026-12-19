package app.omapasswd.android.i18n

import android.content.Context
import androidx.test.core.app.ApplicationProvider
import androidx.test.ext.junit.runners.AndroidJUnit4
import app.omapasswd.android.ui.userMessage
import app.omapasswd.ffi.FfiException
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.annotation.Config

/** Cada código de erro do FFI tem texto nas duas línguas (tarefa 4.4). */
@RunWith(AndroidJUnit4::class)
class ErrorsTest {
    private val all = listOf(
        FfiException.BadCredentials(), FfiException.TooSoon(2500uL), FfiException.NeedsConfirmation("SHA256:x"),
        FfiException.FingerprintMismatch(), FfiException.SecretKeyFormat(), FfiException.WeakKdf("x"),
        FfiException.InviteRejected(), FfiException.EmailTaken(), FfiException.SecondFactorRequired(),
        FfiException.Unavailable("x"), FfiException.Server(503u), FfiException.NoAccount(),
        FfiException.DeviceUnreadable(), FfiException.Locked(), FfiException.PasswordRequired("x"),
        FfiException.NotFound("x"), FfiException.Invalid("x"), FfiException.ReadOnly("x"),
        FfiException.NeedsPassphrase("x"), FfiException.WrongPassphrase("x"), FfiException.KeyChanged("x"),
        FfiException.Sync("x"), FfiException.Store("x"), FfiException.Internal("x"),
    )

    private val res get() = ApplicationProvider.getApplicationContext<Context>().resources

    @Test
    fun todosOsCodigosEmIngles() {
        // Um de cada subclasse: a lista acompanha o `sealed class`.
        assertEquals(FfiException::class.java.permittedSubclasses.size, all.map { it::class }.toSet().size)
        val messages = all.map { it.userMessage(res) }
        assertTrue(messages.all { it.isNotBlank() })
        assertEquals(messages.size, messages.toSet().size)
        assertEquals("Too many attempts. Try again in 3 s.", FfiException.TooSoon(2500uL).userMessage(res))
        assertEquals("The server returned an error (503).", FfiException.Server(503u).userMessage(res))
        assertEquals("Something went wrong. Try again.", IllegalStateException("x").userMessage(res))
    }

    @Test
    @Config(qualifiers = "pt-rBR")
    fun todosOsCodigosEmPortugues() {
        assertEquals("E-mail, senha ou Secret Key incorretos.", FfiException.BadCredentials().userMessage(res))
        assertEquals("Muitas tentativas. Tente de novo em 3 s.", FfiException.TooSoon(2500uL).userMessage(res))
        assertTrue(all.map { it.userMessage(res) }.all { it.isNotBlank() })
    }
}
