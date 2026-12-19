package app.omapasswd.android.platform

import app.omapasswd.android.fake.FakeBiometricGate
import app.omapasswd.android.fake.FakeBootCount
import app.omapasswd.ffi.BiometricStatus
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

/** Cada linha da tabela do D4 (tarefa 5.3). */
class BiometricPolicyTest {
    private val prefs = MemoryPrefs()
    private val boot = FakeBootCount(7)
    private val gate = FakeBiometricGate().apply { store(ByteArray(32)) }
    private val policy = BiometricPolicy(prefs, boot, gate)
    private val on = BiometricStatus(enabled = true, passwordExpired = false)

    @Test
    fun ofereceDepoisDaSenhaNoMesmoBoot() {
        policy.passwordUsed()
        assertNull(policy.block(on))
    }

    @Test
    fun desligadaNoCore() {
        policy.passwordUsed()
        assertEquals(BiometricBlock.NotEnabled, policy.block(on.copy(enabled = false)))
    }

    @Test
    fun semKekGuardadaOuChaveApagada() {
        policy.passwordUsed()
        gate.clear()
        assertEquals(BiometricBlock.NotEnabled, policy.block(on))
    }

    @Test
    fun biometriaForteSumiuDoAparelho() {
        policy.passwordUsed()
        gate.availability = BiometricAvailability.NoStrongBiometric
        assertEquals(BiometricBlock.Unavailable, policy.block(on))
        gate.availability = BiometricAvailability.NoneEnrolled
        assertEquals(BiometricBlock.Unavailable, policy.block(on))
    }

    @Test
    fun aparelhoReiniciado() {
        policy.passwordUsed()
        boot.value = 8
        assertEquals(BiometricBlock.Restarted, policy.block(on))
        // A senha no boot novo volta a liberar.
        policy.passwordUsed()
        assertNull(policy.block(on))
    }

    @Test
    fun bootCountIlegivelContaComoReinicio() {
        policy.passwordUsed()
        boot.value = null
        assertEquals(BiometricBlock.Restarted, policy.block(on))
    }

    @Test
    fun semSenhaDesdeQueOAppFoiInstalado() {
        assertEquals(BiometricBlock.Restarted, policy.block(on))
    }

    @Test
    fun quatorzeDiasSemASenhaMestra() {
        policy.passwordUsed()
        assertEquals(BiometricBlock.PasswordExpired, policy.block(on.copy(passwordExpired = true)))
    }
}
