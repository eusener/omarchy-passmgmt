package app.omapasswd.android.ui

import androidx.compose.material3.Button
import androidx.compose.material3.Text
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.test.SemanticsNodeInteraction
import androidx.compose.ui.test.hasClickAction
import androidx.compose.ui.test.hasContentDescription
import androidx.compose.ui.test.hasSetTextAction
import androidx.compose.ui.test.hasText
import androidx.compose.ui.test.assertIsSelected
import androidx.compose.ui.test.isSelectable
import androidx.compose.ui.test.performScrollTo
import androidx.compose.ui.test.junit4.ComposeContentTestRule
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performTextInput
import androidx.lifecycle.ViewModelStore
import androidx.lifecycle.ViewModelStoreOwner
import androidx.lifecycle.viewmodel.compose.LocalViewModelStoreOwner
import app.omapasswd.android.AppContainer
import app.omapasswd.android.fake.FakeBiometricGate
import app.omapasswd.android.fake.FakeBootCount
import app.omapasswd.android.fake.FakeClipboard
import app.omapasswd.android.platform.FilePicker
import app.omapasswd.android.platform.LocalFilePicker
import app.omapasswd.android.fake.FakeVaultClient
import app.omapasswd.android.fake.TestClock
import app.omapasswd.android.fake.testContainer
import app.omapasswd.android.platform.MemoryPrefs
import app.omapasswd.android.ui.qr.CameraPermission
import app.omapasswd.android.ui.qr.LocalQrOverrides
import app.omapasswd.android.ui.qr.QrOverrides
import app.omapasswd.android.ui.theme.OmapasswdTheme

/**
 * O app inteiro sobre o falso, com uma câmera que "lê" o texto de [qr] e um
 * jeito de simular o processo morto ([restart]).
 */
class AppHarness(val compose: ComposeContentTestRule) {
    val clock = TestClock()
    val fake = FakeVaultClient(clock)
    val bio = FakeBiometricGate()
    val boot = FakeBootCount()
    val prefs = MemoryPrefs()
    val clip = FakeClipboard()

    /** O seletor de arquivos do Android, trocado pelo teste. */
    var picker: FilePicker? = null
    lateinit var container: AppContainer

    /** O texto que a câmera falsa lê. */
    var qr = ""
    var cameraGranted = true
    var cameraDenied = false

    private var generation by mutableIntStateOf(0)

    private val permission = object : CameraPermission {
        override val granted get() = cameraGranted
        override val denied get() = cameraDenied
        override fun request() = Unit
    }

    private val overrides = QrOverrides(permission) { onText ->
        Button(onClick = { onText(qr) }) { Text("Simulate QR") }
    }

    fun newContainer() = testContainer(fake, biometric = bio, bootCount = boot, prefs = prefs, clipboard = clip)

    fun show() {
        container = newContainer()
        compose.setContent {
            key(generation) {
                val owner = remember { object : ViewModelStoreOwner { override val viewModelStore = ViewModelStore() } }
                CompositionLocalProvider(LocalViewModelStoreOwner provides owner, LocalQrOverrides provides overrides, LocalFilePicker provides picker) {
                    OmapasswdTheme(dynamicColor = false) { AppRoot(container) }
                }
            }
        }
        compose.waitForIdle()
    }

    /** Conta no aparelho e cofre destravado: abre direto nas abas. */
    fun openVault() {
        if (fake.account() == null) fake.seedAccount()
        kotlinx.coroutines.runBlocking { fake.unlock(fake.server.password) }
        show()
    }

    /** O processo morreu e o app abriu de novo: só o disco (o falso) sobrevive. */
    fun restart() {
        container = newContainer()
        generation++
        compose.waitForIdle()
    }

    /** Biometria ativada logo depois de um desbloqueio com a senha, e o cofre travado de novo. */
    fun enableBiometric() = kotlinx.coroutines.runBlocking {
        fake.unlock(fake.server.password)
        bio.store(fake.enableBiometric(fake.server.password))
        app.omapasswd.android.platform.BiometricPolicy(prefs, boot, bio).passwordUsed()
        fake.lock()
    }

    fun field(label: String): SemanticsNodeInteraction = compose.onNode(hasText(label) and hasSetTextAction())

    fun type(label: String, text: String) = field(label).performTextInput(text)

    fun click(text: String) {
        compose.onNode(hasText(text) and hasClickAction()).performClick()
        compose.waitForIdle()
    }

    /** Clica num item que pode estar fora da tela, rolando até ele. */
    fun scrollClick(text: String) {
        compose.onNode(hasText(text) and hasClickAction()).performScrollTo().performClick()
        compose.waitForIdle()
    }

    fun clickIcon(description: String) {
        compose.onNode(hasContentDescription(description) and hasClickAction()).performClick()
        compose.waitForIdle()
    }

    /** Uma linha que abre algo (o item da lista, por exemplo), não um aviso com o mesmo texto. */
    fun listed(text: String) = compose.onNode(hasText(text, substring = true) and hasClickAction()).assertExists()

    fun shows(text: String) = compose.onNode(hasText(text, substring = true)).assertExists()

    /** A aba Cofre aberta: só existe com o cofre destravado. */
    fun unlocked() = compose.onNode(hasText("Vault") and isSelectable()).assertIsSelected()
}
