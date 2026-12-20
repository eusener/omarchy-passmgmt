package app.omapasswd.android

import android.hardware.biometrics.BiometricManager
import android.security.keystore.KeyGenParameterSpec
import android.security.keystore.KeyProperties
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import app.omapasswd.android.clip.AndroidClipboardPort
import app.omapasswd.android.clip.SecureClipboard
import app.omapasswd.android.data.FfiVaultClient
import app.omapasswd.android.platform.KeystoreBiometricGate
import app.omapasswd.android.platform.KeystoreSecretStore
import app.omapasswd.android.platform.MemoryPrefs
import app.omapasswd.android.platform.SystemAppLanguage
import app.omapasswd.android.platform.SystemBootCount
import app.omapasswd.android.platform.SystemDeviceSecurity
import java.io.File
import java.security.KeyStore
import java.time.Clock
import javax.crypto.KeyGenerator
import kotlinx.coroutines.runBlocking
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith

/**
 * Sair da conta com o FFI de verdade (tarefa 7.4): somem a pasta `accounts/`
 * da conta, a chave do `SecretStore` e a chave de biometria. Precisa do
 * servidor de teste ([TestAccount]).
 */
@RunWith(AndroidJUnit4::class)
class SignOutFfiTest {
    private val ctx = InstrumentationRegistry.getInstrumentation().targetContext
    private val dir = File(ctx.cacheDir, "signout-test").apply { deleteRecursively() }
    private val storeAlias = "omapasswd-signout-test"
    private val bioAlias = "omapasswd-biometric-signout-test"
    private val keyStore = KeyStore.getInstance("AndroidKeyStore").apply { load(null) }

    @After
    fun cleanup() {
        dir.deleteRecursively()
        listOf(storeAlias, bioAlias).forEach { if (keyStore.containsAlias(it)) keyStore.deleteEntry(it) }
    }

    @Test
    fun sairApagaContaChaveEBiometria() = runBlocking {
        TestAccount.requireServer()
        val prefs = MemoryPrefs()
        val store = KeystoreSecretStore(storeAlias)
        val accounts = File(dir, "accounts")
        val client = FfiVaultClient.open(accounts, store)
        TestAccount.register(client, "sair@exemplo.com", slot = 1)
        val container = AppContainer(
            client = client,
            clock = Clock.systemDefaultZone(),
            deviceSecurity = SystemDeviceSecurity(ctx),
            language = SystemAppLanguage(ctx),
            prefs = prefs,
            biometric = KeystoreBiometricGate(prefs, { ctx.getSystemService(BiometricManager::class.java) }, bioAlias),
            bootCount = SystemBootCount(ctx),
            deviceName = "Emulador",
            openDir = File(dir, "open"),
            clipboard = SecureClipboard(AndroidClipboardPort(ctx), Clock.systemDefaultZone(), prefs) { },
            deleteDeviceKey = store::deleteKey,
        )
        // A chave de biometria de verdade pede uma digital cadastrada, que o
        // emulador não tem; uma chave comum com o mesmo nome faz o papel dela.
        KeyGenerator.getInstance(KeyProperties.KEY_ALGORITHM_AES, "AndroidKeyStore").apply {
            init(KeyGenParameterSpec.Builder(bioAlias, KeyProperties.PURPOSE_ENCRYPT).setBlockModes(KeyProperties.BLOCK_MODE_GCM).setEncryptionPaddings(KeyProperties.ENCRYPTION_PADDING_NONE).build())
        }.generateKey()
        File(dir, "open/anexo").apply { parentFile!!.mkdirs(); writeText("decifrado") }

        assertTrue(keyStore.containsAlias(storeAlias))
        assertTrue(keyStore.containsAlias(bioAlias))
        assertEquals(1, accounts.listFiles { f -> f.isDirectory && !f.name.startsWith(".") }!!.size)
        assertEquals(0L, client.pendingChanges().toLong())

        container.signOut()

        assertNull(client.account())
        assertEquals(0, accounts.listFiles()?.count { it.isDirectory } ?: 0)
        assertFalse("chave do SecretStore", keyStore.apply { load(null) }.containsAlias(storeAlias))
        assertFalse("chave de biometria", keyStore.containsAlias(bioAlias))
        assertFalse("anexos decifrados", File(dir, "open").exists())
    }
}
