package app.omapasswd.android.fake

import app.omapasswd.android.AppContainer
import app.omapasswd.android.clip.SecureClipboard
import app.omapasswd.android.platform.AppLanguage
import app.omapasswd.android.platform.BootCount
import app.omapasswd.android.platform.DeviceSecurity
import app.omapasswd.android.platform.MemoryPrefs
import app.omapasswd.android.platform.Prefs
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

/** `Settings.Global.BOOT_COUNT`; `null` simula o valor ilegível. */
class FakeBootCount(var value: Long? = 7) : BootCount {
    override fun read() = value
}

/** Um container com o falso, o relógio de teste e tudo no thread principal. */
fun testContainer(
    client: FakeVaultClient = FakeVaultClient(TestClock()),
    security: FakeDeviceSecurity = FakeDeviceSecurity(),
    language: AppLanguage = FakeAppLanguage(),
    biometric: FakeBiometricGate = FakeBiometricGate(),
    bootCount: FakeBootCount = FakeBootCount(),
    prefs: Prefs = MemoryPrefs(),
    openDir: java.io.File? = null,
    clipboard: FakeClipboard = FakeClipboard(),
) = AppContainer(
    client = client,
    clock = client.clock,
    deviceSecurity = security,
    language = language,
    prefs = prefs,
    biometric = biometric,
    bootCount = bootCount,
    deviceName = "Pixel de teste",
    openDir = openDir,
    clipboard = SecureClipboard(clipboard, client.clock, prefs, clipboard),
    io = Dispatchers.Main.immediate,
)
