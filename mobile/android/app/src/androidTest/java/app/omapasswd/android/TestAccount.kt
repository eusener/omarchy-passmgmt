package app.omapasswd.android

import android.system.Os
import androidx.test.platform.app.InstrumentationRegistry
import app.omapasswd.android.data.VaultClient
import app.omapasswd.ffi.EnterOutcome
import app.omapasswd.ffi.FfiException
import app.omapasswd.ffi.RegisterRequest
import kotlinx.coroutines.withTimeout
import org.junit.Assert.assertTrue
import org.junit.Assume.assumeTrue

/**
 * Cadastra uma conta no servidor de teste que o `tools/connected-test.sh` sobe
 * (argumentos `serverUrl` e `invite`). Sem eles, o teste é pulado.
 */
object TestAccount {
    /** A URL e os convites; cada convite serve para um cadastro. */
    fun requireServer(): Pair<String, List<String>> {
        val args = InstrumentationRegistry.getArguments()
        val url = args.getString("serverUrl")
        val invites = args.getString("invites")
        assumeTrue("sem servidor de teste (use tools/connected-test.sh)", url != null && invites != null)
        Os.setenv("OMAPASSWD_TEST_KDF_FLOOR", "1", true)
        return url!! to invites!!.split(",")
    }

    /** Cadastra com o convite de número [slot]: cada teste usa o seu. */
    suspend fun register(client: VaultClient, email: String, slot: Int) {
        val (url, invites) = requireServer()
        val invite = invites[slot]
        val req = RegisterRequest(url, invite, email, PASSWORD, null, "Emulador")
        val fp = try {
            client.register(req)
            error("devia pedir a confirmação da impressão digital")
        } catch (e: FfiException.NeedsConfirmation) {
            e.fingerprint
        }
        val out = withTimeout(120_000) { client.register(req.copy(fingerprint = fp)) }
        assertTrue(out is EnterOutcome.Done)
    }

    const val PASSWORD = "senha mestra de teste"
}
