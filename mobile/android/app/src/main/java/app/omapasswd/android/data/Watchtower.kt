package app.omapasswd.android.data

import app.omapasswd.android.platform.Prefs
import app.omapasswd.ffi.ItemData
import app.omapasswd.ffi.ItemRecord

/**
 * A verificação de vazamentos (D10): a opção de desligar fica neste aparelho,
 * como o `breach_check` dos ajustes do desktop; o "ignorar" de cada item é
 * sincronizado pelo `core`.
 */
class Watchtower(private val client: VaultClient, private val prefs: Prefs) {
    var breachCheck: Boolean
        get() = prefs.getBoolean(BREACH_CHECK, true)
        set(v) = prefs.putBoolean(BREACH_CHECK, v)

    /** Ao destravar: a verificação completa, se a última tem mais de 7 dias. */
    suspend fun checkIfDue() {
        if (!breachCheck) return
        val report = runCatching { client.watchtowerReport(true) }.getOrNull() ?: return
        if (report.checkDue) runCatching { client.watchtowerCheck(false) }
    }

    /**
     * Ao salvar: em quantos vazamentos a senha nova aparece (0 se a opção está
     * desligada, se a senha não mudou ou sem rede).
     */
    suspend fun checkSaved(before: ItemRecord?, after: ItemRecord): Long {
        if (!breachCheck) return 0
        val pw = (after.data as? ItemData.Login)?.password ?: (after.data as? ItemData.WifiNetwork)?.password
        if (pw.isNullOrEmpty()) return 0
        val old = (before?.data as? ItemData.Login)?.password ?: (before?.data as? ItemData.WifiNetwork)?.password
        if (pw == old) return 0
        return runCatching { client.checkPassword(pw).toLong() }.getOrDefault(0)
    }

    private companion object {
        const val BREACH_CHECK = "watchtower.breach_check"
    }
}
