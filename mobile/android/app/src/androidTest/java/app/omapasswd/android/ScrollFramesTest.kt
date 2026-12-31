package app.omapasswd.android

import android.os.ParcelFileDescriptor
import android.util.Log
import androidx.test.core.app.ActivityScenario
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import app.omapasswd.android.fake.FakeDeviceSecurity
import app.omapasswd.android.fake.FakeVaultClient
import app.omapasswd.android.fake.TestClock
import app.omapasswd.android.fake.testContainer
import kotlinx.coroutines.runBlocking
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith

/**
 * Rola 500 logins e anota o tempo de quadro do `dumpsys gfxinfo` no logcat
 * ("ScrollFrames"). O número depende do aparelho: compare duas versões do app
 * no mesmo, em vez de exigir um valor aqui.
 */
@RunWith(AndroidJUnit4::class)
class ScrollFramesTest {
    private val instrumentation = InstrumentationRegistry.getInstrumentation()

    private fun shell(command: String): String =
        ParcelFileDescriptor.AutoCloseInputStream(instrumentation.uiAutomation.executeShellCommand(command)).bufferedReader().use { it.readText() }

    @Test
    fun rolar500Logins() {
        val app = instrumentation.targetContext.applicationContext as OmapasswdApp
        val fake = FakeVaultClient(TestClock()).apply { seedAccount() }
        val vault = fake.vaultId("Pessoal")
        repeat(500) { fake.login(vault, "Login %03d".format(it), "ana$it", "senha-$it-comprida") }
        runBlocking { fake.unlock(fake.server.password) }
        app.container = testContainer(fake, FakeDeviceSecurity(true))
        ActivityScenario.launch(MainActivity::class.java).use {
            Thread.sleep(3_000)
            val metrics = app.resources.displayMetrics
            val x = metrics.widthPixels / 2
            val low = metrics.heightPixels * 7 / 10
            val high = metrics.heightPixels * 3 / 10
            // A primeira passada compila e aquece; só a segunda conta.
            for (measured in listOf(false, true)) {
                shell("dumpsys gfxinfo ${app.packageName} reset")
                repeat(10) { shell("input swipe $x $low $x $high 250") }
                repeat(10) { shell("input swipe $x $high $x $low 250") }
                if (!measured) continue
                val report = shell("dumpsys gfxinfo ${app.packageName}").lines().filter { "percentile" in it || "frames rendered" in it }
                report.forEach { Log.i("ScrollFrames", it.trim()) }
                val frames = report.first { "frames rendered" in it }.substringAfter(':').trim().toInt()
                assertTrue("a lista não rolou: $frames quadros", frames > 20)
            }
        }
    }
}
