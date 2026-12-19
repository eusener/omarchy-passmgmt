package app.omapasswd.android

import android.content.Context
import android.hardware.biometrics.BiometricManager
import android.os.Build
import app.omapasswd.android.data.FfiVaultClient
import app.omapasswd.android.data.VaultClient
import app.omapasswd.android.lock.AutoLock
import app.omapasswd.android.lock.LockSettings
import app.omapasswd.android.platform.AppLanguage
import app.omapasswd.android.platform.BiometricGate
import app.omapasswd.android.platform.BiometricPolicy
import app.omapasswd.android.platform.BootCount
import app.omapasswd.android.platform.DeviceSecurity
import app.omapasswd.android.platform.KeystoreBiometricGate
import app.omapasswd.android.platform.KeystoreSecretStore
import app.omapasswd.android.platform.Prefs
import app.omapasswd.android.platform.SharedPrefs
import app.omapasswd.android.platform.SystemAppLanguage
import app.omapasswd.android.platform.SystemBootCount
import app.omapasswd.android.platform.SystemDeviceSecurity
import kotlinx.coroutines.CoroutineDispatcher
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.launch
import java.io.File
import java.time.Clock

/** As dependências do app, montadas à mão (D1). Os testes montam a sua com o falso. */
class AppContainer(
    val client: VaultClient,
    val clock: Clock,
    val deviceSecurity: DeviceSecurity,
    val language: AppLanguage,
    val prefs: Prefs,
    val biometric: BiometricGate,
    val bootCount: BootCount,
    /** O nome do aparelho na lista de dispositivos da conta. */
    val deviceName: String,
    /** Os anexos decifrados para abrir (D9). */
    val openDir: File?,
    /** Onde rodam as chamadas que tocam disco ou Keystore; os testes passam o principal. */
    val io: CoroutineDispatcher = Dispatchers.IO,
    val appScope: CoroutineScope = CoroutineScope(SupervisorJob() + Dispatchers.Main.immediate),
) {
    val lockSettings = LockSettings(prefs)
    val biometricPolicy = BiometricPolicy(prefs, bootCount, biometric)
    val autoLock = AutoLock(client, lockSettings, clock, appScope, openDir)

    init {
        // A senha mudou em outro aparelho: o `core` já travou e desligou a
        // biometria; o app apaga a chave do Keystore e diz por quê (D4).
        appScope.launch {
            client.events.locked.collect {
                biometric.clear()
                autoLock.unlockChanged()
            }
        }
    }

    companion object {
        fun create(context: Context): AppContainer {
            val app = context.applicationContext
            val prefs = SharedPrefs(app.getSharedPreferences("omapasswd", Context.MODE_PRIVATE))
            return AppContainer(
                client = FfiVaultClient.open(File(app.filesDir, "accounts"), KeystoreSecretStore()),
                clock = Clock.systemDefaultZone(),
                deviceSecurity = SystemDeviceSecurity(app),
                language = SystemAppLanguage(app),
                prefs = prefs,
                biometric = KeystoreBiometricGate(prefs, { app.getSystemService(BiometricManager::class.java) }),
                bootCount = SystemBootCount(app),
                deviceName = listOf(Build.MANUFACTURER.replaceFirstChar(Char::uppercase), Build.MODEL)
                    .distinct().joinToString(" ").take(60),
                openDir = File(app.cacheDir, "open"),
            )
        }
    }
}
