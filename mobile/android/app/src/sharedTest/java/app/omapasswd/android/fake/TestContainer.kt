package app.omapasswd.android.fake

import app.omapasswd.android.AppContainer
import app.omapasswd.android.platform.AppLanguage
import app.omapasswd.android.platform.DeviceSecurity
import kotlinx.coroutines.Dispatchers

class FakeDeviceSecurity(var secure: Boolean = true) : DeviceSecurity {
    override fun isDeviceSecure() = secure
}

class FakeAppLanguage(var tag: String? = null) : AppLanguage {
    val changes = mutableListOf<String?>()
    override fun current() = tag
    override fun set(tag: String?) {
        this.tag = tag
        changes += tag
    }
}

/** Um container com o falso, o relógio de teste e tudo no thread principal. */
fun testContainer(
    client: FakeVaultClient = FakeVaultClient(TestClock()),
    security: FakeDeviceSecurity = FakeDeviceSecurity(),
    language: AppLanguage = FakeAppLanguage(),
) = AppContainer(client, client.clock, security, language, io = Dispatchers.Main.immediate)
