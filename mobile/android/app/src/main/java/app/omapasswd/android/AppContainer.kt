package app.omapasswd.android

import android.content.Context
import app.omapasswd.android.data.FfiVaultClient
import app.omapasswd.android.data.VaultClient
import app.omapasswd.android.platform.AppLanguage
import app.omapasswd.android.platform.DeviceSecurity
import app.omapasswd.android.platform.KeystoreSecretStore
import app.omapasswd.android.platform.SystemAppLanguage
import app.omapasswd.android.platform.SystemDeviceSecurity
import kotlinx.coroutines.CoroutineDispatcher
import kotlinx.coroutines.Dispatchers
import java.io.File
import java.time.Clock

/** As dependências do app, montadas à mão (D1). Os testes montam a sua com o falso. */
class AppContainer(
    val client: VaultClient,
    val clock: Clock,
    val deviceSecurity: DeviceSecurity,
    val language: AppLanguage,
    /** Onde rodam as chamadas que tocam disco ou Keystore; os testes passam o principal. */
    val io: CoroutineDispatcher = Dispatchers.IO,
) {
    companion object {
        fun create(context: Context): AppContainer {
            val app = context.applicationContext
            return AppContainer(
                client = FfiVaultClient.open(File(app.filesDir, "accounts"), KeystoreSecretStore()),
                clock = Clock.systemDefaultZone(),
                deviceSecurity = SystemDeviceSecurity(app),
                language = SystemAppLanguage(app),
            )
        }
    }
}
