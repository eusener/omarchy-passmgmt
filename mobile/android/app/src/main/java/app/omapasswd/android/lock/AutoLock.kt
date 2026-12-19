package app.omapasswd.android.lock

import app.omapasswd.android.data.VaultClient
import app.omapasswd.android.platform.Prefs
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.launch
import java.io.File
import java.time.Clock

/** As regras de travar (D5). Os dois primeiros gatilhos podem ser desligados. */
class LockSettings(private val prefs: Prefs) {
    var onScreenOff: Boolean
        get() = prefs.getBoolean(SCREEN_OFF, true)
        set(v) = prefs.putBoolean(SCREEN_OFF, v)

    var onLeave: Boolean
        get() = prefs.getBoolean(LEAVE, true)
        set(v) = prefs.putBoolean(LEAVE, v)

    /** Minutos de inatividade; 10 por padrão. */
    var inactivityMinutes: Long
        get() = prefs.getLong(INACTIVITY) ?: 10
        set(v) = prefs.putLong(INACTIVITY, v)

    private companion object {
        const val SCREEN_OFF = "lock.screen_off"
        const val LEAVE = "lock.leave"
        const val INACTIVITY = "lock.inactivity_minutes"
    }
}

/** Por que o cofre travou, para a tela "Cofre travado". */
enum class LockReason { ScreenOff, Left, Inactivity, Button, UnlockChanged }

/**
 * Os gatilhos de bloqueio (D5): tela apagada, sair do app, inatividade e o
 * botão "Travar". Quem chama cada gatilho é a plataforma (receiver,
 * `ProcessLifecycleOwner`, toques); aqui fica só a decisão, testável com
 * relógio falso.
 */
class AutoLock(
    private val client: VaultClient,
    val settings: LockSettings,
    private val clock: Clock,
    private val scope: CoroutineScope,
    /** Os anexos decifrados para abrir (D9), apagados ao travar. */
    private val openDir: File?,
) {
    private var lastTouch = clock.millis()
    private var expectedExitUntil: Long? = null

    private val _reason = MutableStateFlow<LockReason?>(null)

    /** O motivo do último bloqueio, até o próximo desbloqueio. */
    val reason: StateFlow<LockReason?> = _reason.asStateFlow()

    /** Qualquer toque na tela. */
    fun touched() {
        lastTouch = clock.millis()
    }

    /** Chamado periodicamente: trava depois do tempo de inatividade. */
    fun tick() {
        val limit = settings.inactivityMinutes * 60_000
        if (limit > 0 && clock.millis() - lastTouch >= limit) lock(LockReason.Inactivity)
    }

    fun screenOff() {
        if (settings.onScreenOff) lock(LockReason.ScreenOff)
    }

    /** O app foi para segundo plano (`ON_STOP` do processo). */
    fun left() {
        val until = expectedExitUntil
        if (until != null && clock.millis() < until) return
        expectedExitUntil = null
        if (settings.onLeave) lock(LockReason.Left)
    }

    /** O app voltou ao primeiro plano: uma saída esperada sem resultado acaba aqui. */
    fun returned() {
        expectedExitUntil = null
        touched()
    }

    /**
     * Antes de abrir o seletor de arquivos, o "Salvar como" ou outro app para
     * um anexo: sair do app não trava por até 5 minutos.
     */
    fun expectExit() {
        expectedExitUntil = clock.millis() + EXPECTED_EXIT_MS
    }

    fun button() = lock(LockReason.Button)

    /** O sync descobriu que a senha mudou em outro aparelho. */
    fun unlockChanged() {
        _reason.value = LockReason.UnlockChanged
        wipeOpenDir()
    }

    /** O cofre destravou: o motivo antigo some e a inatividade recomeça. */
    fun unlocked() {
        _reason.value = null
        touched()
    }

    private fun lock(reason: LockReason) {
        scope.launch {
            if (!client.isUnlocked()) return@launch
            _reason.value = reason
            client.lock()
            wipeOpenDir()
        }
    }

    private fun wipeOpenDir() {
        openDir?.deleteRecursively()
    }

    companion object {
        const val EXPECTED_EXIT_MS = 5 * 60_000L
    }
}
