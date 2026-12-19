package app.omapasswd.android.platform

import android.app.KeyguardManager
import android.content.Context
import android.content.Intent
import android.provider.Settings

/** O aparelho tem PIN, padrão ou senha? (D3) */
interface DeviceSecurity {
    fun isDeviceSecure(): Boolean

    /** Abre as configurações do Android onde se cria o bloqueio de tela. */
    fun lockSettingsIntent(): Intent = Intent(Settings.ACTION_SECURITY_SETTINGS)
}

class SystemDeviceSecurity(private val context: Context) : DeviceSecurity {
    override fun isDeviceSecure(): Boolean =
        context.getSystemService(KeyguardManager::class.java).isDeviceSecure
}
