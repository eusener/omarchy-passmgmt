package app.omapasswd.android.platform

import app.omapasswd.ffi.BiometricStatus

/** Por que a biometria não é oferecida agora (D4). */
enum class BiometricBlock {
    /** Desligada, ou sem KEK guardada. */
    NotEnabled,

    /** O aparelho perdeu a biometria forte. */
    Unavailable,

    /** O aparelho reiniciou (ou o `BOOT_COUNT` não pôde ser lido). */
    Restarted,

    /** 14 dias sem a senha mestra (o `core` conta). */
    PasswordExpired,
}

/** As regras da tabela do D4, sem Android: testáveis na JVM. */
class BiometricPolicy(
    private val prefs: Prefs,
    private val bootCount: BootCount,
    private val gate: BiometricGate,
) {
    /** `null` quando a biometria pode ser oferecida. */
    fun block(status: BiometricStatus): BiometricBlock? {
        if (!status.enabled || !gate.isEnrolled()) return BiometricBlock.NotEnabled
        if (gate.availability() != BiometricAvailability.Available) return BiometricBlock.Unavailable
        val boot = bootCount.read() ?: return BiometricBlock.Restarted
        if (prefs.getLong(BOOT_AT_PASSWORD) != boot) return BiometricBlock.Restarted
        if (status.passwordExpired) return BiometricBlock.PasswordExpired
        return null
    }

    /** Depois de um desbloqueio completo com a senha: guarda o boot atual. */
    fun passwordUsed() {
        prefs.putLong(BOOT_AT_PASSWORD, bootCount.read())
    }

    companion object {
        private const val BOOT_AT_PASSWORD = "biometric.boot_at_password"
    }
}
