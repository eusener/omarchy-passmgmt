package app.omapasswd.android.ui

import app.omapasswd.android.ui.components.Relief
import androidx.compose.ui.test.performScrollToNode
import androidx.compose.ui.test.hasAnyDescendant
import androidx.compose.ui.test.hasScrollToNodeAction
import app.omapasswd.android.fake.FakeDeviceSecurity
import androidx.test.core.app.ApplicationProvider
import androidx.annotation.StringRes
import android.content.Context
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
import androidx.compose.ui.test.junit4.AndroidComposeTestRule
import androidx.compose.ui.test.junit4.ComposeContentTestRule
import androidx.compose.ui.test.junit4.StateRestorationTester
import androidx.compose.runtime.Composable
import androidx.compose.runtime.mutableStateOf
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalWindowInfo
import androidx.compose.ui.platform.WindowInfo
import androidx.compose.ui.unit.DpSize
import androidx.compose.ui.unit.IntSize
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
    init {
        // Toda ação dos testes de UI passa pelo Accessibility Test Framework
        // (alvos de toque, rótulos, contraste), como pede a tarefa 8.2.
        compose.accessibilityChecks()
    }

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

    /** Com bloqueio de tela no aparelho. */
    var secure = true

    /** A força pedida para o fundo pela tela atual; só com [onlyTabs]. */
    var relief: Relief? = null

    /** Mostra só as abas, sem o portão, para ler [relief]. */
    var onlyTabs = false

    /** Um texto do app no idioma do teste. */
    fun s(@StringRes id: Int, vararg args: Any) = ApplicationProvider.getApplicationContext<Context>().getString(id, *args)

    fun newContainer() = testContainer(fake, FakeDeviceSecurity(secure), biometric = bio, bootCount = boot, prefs = prefs, clipboard = clip)

    /** Tema escuro nas capturas. */
    var dark = false

    /** Cores dinâmicas do Material You, como num aparelho de verdade. */
    var dynamic = false

    /** O tamanho da janela, quando o teste a estreita ou gira; nulo é o do perfil. */
    var window by mutableStateOf<DpSize?>(null)

    /** Os ViewModels sobrevivem a girar a tela, como no Android. */
    private val owner = object : ViewModelStoreOwner { override val viewModelStore = ViewModelStore() }

    /** Com [restoration], o teste pode simular a tela recriada (girar o aparelho). */
    fun show(restoration: StateRestorationTester? = null) {
        container = newContainer()
        val set: (@Composable () -> Unit) -> Unit = restoration?.let { r -> { c -> r.setContent(c) } } ?: { c -> compose.setContent(c) }
        set {
            key(generation) {
                val real = LocalWindowInfo.current
                val density = LocalDensity.current
                val size = window
                val info = if (size == null) real else object : WindowInfo by real {
                    override val containerSize get() = with(density) { IntSize(size.width.roundToPx(), size.height.roundToPx()) }
                }
                CompositionLocalProvider(
                    LocalViewModelStoreOwner provides owner,
                    LocalQrOverrides provides overrides,
                    LocalFilePicker provides picker,
                    LocalWindowInfo provides info,
                ) {
                    OmapasswdTheme(darkTheme = dark, dynamicColor = dynamic) {
                        if (onlyTabs) MainScaffold(container, onRelief = { relief = it }) else AppRoot(container)
                    }
                }
            }
        }
        compose.waitForIdle()
    }

    /** Conta no aparelho e cofre destravado: abre direto nas abas. */
    fun openVault(restoration: StateRestorationTester? = null) {
        if (fake.account() == null) fake.seedAccount()
        kotlinx.coroutines.runBlocking { fake.unlock(fake.server.password) }
        show(restoration)
    }

    /** O processo morreu e o app abriu de novo: só o disco (o falso) sobrevive. */
    fun restart() {
        container = newContainer()
        owner.viewModelStore.clear()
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

    /** Clica em algo que pode estar fora da tela, inclusive numa lista que só compõe o visível. */
    fun reach(text: String) {
        val target = hasText(text) and hasClickAction()
        if (compose.onAllNodes(target).fetchSemanticsNodes().isEmpty()) {
            val lists = compose.onAllNodes(hasScrollToNodeAction() and hasAnyDescendant(hasClickAction()))
            repeat(lists.fetchSemanticsNodes().size) { i -> runCatching { lists[i].performScrollToNode(target) } }
        } else {
            runCatching { compose.onNode(target).performScrollTo() }
        }
        compose.onNode(target).performClick()
        compose.waitForIdle()
    }

    fun tab(@StringRes id: Int) {
        compose.onNode(hasText(s(id)) and isSelectable()).performClick()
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
