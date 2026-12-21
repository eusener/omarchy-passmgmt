package app.omapasswd.android.ui.qr

import androidx.compose.material3.Text
import androidx.compose.ui.test.hasClickAction
import androidx.compose.ui.test.hasSetTextAction
import androidx.compose.ui.test.hasText
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.onRoot
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performTextInput
import androidx.test.ext.junit.runners.AndroidJUnit4
import app.omapasswd.android.ui.PHONE
import app.omapasswd.android.ui.theme.OmapasswdTheme
import com.github.takahirom.roborazzi.captureRoboImage
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import app.omapasswd.android.ui.accessibilityChecks
import org.junit.Before
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode

/** A leitura de QR (tarefa 5.1). */
@RunWith(AndroidJUnit4::class)
@GraphicsMode(GraphicsMode.Mode.NATIVE)
@Config(qualifiers = PHONE)
class QrTest {
    @get:Rule val compose = createComposeRule()

    @Before
    fun accessibilityChecks() = compose.accessibilityChecks()

    @Test
    fun osTresFormatos() {
        assertEquals(QrKind.Pairing, QrKind.of("omapasswd-pair:1:abc"))
        assertEquals(QrKind.Kit, QrKind.of("  omapasswd-kit:1:https://c|ana@x|OP1-AAAAA\n"))
        assertEquals(QrKind.Totp, QrKind.of("otpauth://totp/Banco:ana?secret=JBSWY3DPEHPK3PXP"))
        assertEquals(QrKind.Totp, QrKind.of("OTPAUTH://totp/x?secret=A"))
        assertEquals(QrKind.Unknown, QrKind.of("omapasswd-pair:2:versao-futura"))
        assertEquals(QrKind.Unknown, QrKind.of("https://exemplo.com"))
    }

    private fun scanner(granted: Boolean, denied: Boolean, onResult: (String) -> Unit) {
        val permission = object : CameraPermission {
            override val granted = granted
            override val denied = denied
            override fun request() = Unit
        }
        compose.setContent {
            OmapasswdTheme(dynamicColor = false) {
                QrScanner(setOf(QrKind.Pairing), "Point the camera at the QR.", onResult, permission = permission, camera = { Text("camera") })
            }
        }
    }

    @Test
    fun permissaoNegadaOfereceODigitado() {
        var got: String? = null
        scanner(granted = false, denied = true) { got = it }
        compose.onNodeWithText("No access to the camera", substring = true).assertExists()
        compose.onNodeWithText("camera").assertDoesNotExist()
        compose.onNode(hasText("Open settings") and hasClickAction()).assertExists()
        compose.onRoot().captureRoboImage("src/test/screenshots/qr_camera_denied_light.png")
        compose.onNode(hasText("Type the code") and hasClickAction()).performClick()
        compose.onNode(hasSetTextAction()).performTextInput("omapasswd-pair:1:digitado")
        compose.onNode(hasText("Continue") and hasClickAction()).performClick()
        assertEquals("omapasswd-pair:1:digitado", got)
    }

    @Test
    fun qrDeOutroTipoNaoServe() {
        var got: String? = null
        scanner(granted = false, denied = true) { got = it }
        compose.onNode(hasText("Type the code") and hasClickAction()).performClick()
        compose.onNode(hasSetTextAction()).performTextInput("otpauth://totp/x?secret=A")
        compose.onNode(hasText("Continue") and hasClickAction()).performClick()
        assertNull(got)
    }

    @Test
    fun comPermissaoMostraACamera() {
        scanner(granted = true, denied = false) {}
        compose.onNodeWithText("camera").assertExists()
        compose.onNodeWithText("Looking for a QR…").assertExists()
    }
}
