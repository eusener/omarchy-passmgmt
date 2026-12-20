package app.omapasswd.android.clip

import app.omapasswd.android.platform.Prefs
import java.security.MessageDigest
import java.time.Clock

/** A área de transferência do Android, trocável nos testes. */
interface ClipboardPort {
    /** Copia marcando como sensível (`EXTRA_IS_SENSITIVE`). */
    fun setSensitive(label: String, text: String)

    fun clear()

    /** O texto atual, ou `null` se o Android não deixa ler (app em segundo plano). */
    fun read(): String?

    /** Avisa quando qualquer app copia algo. */
    fun onChanged(listener: () -> Unit)
}

/** Agenda a limpeza no tempo, mesmo com o app em segundo plano (WorkManager no app). */
fun interface ClearScheduler {
    fun schedule(delayMs: Long)
}

/**
 * A cópia segura do D7: marca como sensível, limpa no tempo se ainda for o
 * que o app copiou e, se não deu, limpa ao voltar ao app. Guarda só o hash do
 * texto copiado, nunca o texto.
 */
class SecureClipboard(
    private val port: ClipboardPort,
    private val clock: Clock,
    private val prefs: Prefs,
    private val scheduler: ClearScheduler,
) {
    /** Segundos até limpar; 90 por padrão (Ajustes muda). */
    var timeoutSecs: Long
        get() = prefs.getLong(TIMEOUT) ?: 90
        set(v) = prefs.putLong(TIMEOUT, v)

    private var copying = false

    init {
        port.onChanged {
            // A nossa própria cópia também avisa; só conta a de outro app.
            if (!copying && prefs.getLong(DUE) != null) prefs.putBoolean(OTHER, true)
        }
    }

    /** Copia e devolve em quantos segundos a área de transferência será limpa. */
    fun copy(label: String, text: String): Long {
        val secs = timeoutSecs
        copying = true
        try {
            port.setSensitive(label, text)
        } finally {
            copying = false
        }
        prefs.putString(HASH, hash(text))
        prefs.putLong(DUE, clock.millis() + secs * 1000)
        prefs.putBoolean(OTHER, false)
        scheduler.schedule(secs * 1000)
        return secs
    }

    /**
     * Limpa se o tempo venceu. Em primeiro plano confere o conteúdo pelo hash;
     * em segundo plano o Android não deixa ler, então limpa só se nenhum app
     * copiou outra coisa depois.
     */
    fun clearIfDue() {
        val due = prefs.getLong(DUE) ?: return
        if (clock.millis() < due) return
        val current = port.read()
        val ours = if (current != null) hash(current) == prefs.getString(HASH) else !prefs.getBoolean(OTHER, false)
        if (ours) port.clear()
        forget()
    }

    /** O app voltou ao primeiro plano. */
    fun onForeground() = clearIfDue()

    private fun forget() {
        prefs.putString(HASH, null)
        prefs.putLong(DUE, null)
        prefs.putBoolean(OTHER, false)
    }

    private fun hash(text: String): String =
        MessageDigest.getInstance("SHA-256").digest(text.toByteArray()).joinToString("") { "%02x".format(it) }

    private companion object {
        const val TIMEOUT = "clipboard.timeout_secs"
        const val HASH = "clipboard.hash"
        const val DUE = "clipboard.due_at"
        const val OTHER = "clipboard.other_copy"
    }
}
