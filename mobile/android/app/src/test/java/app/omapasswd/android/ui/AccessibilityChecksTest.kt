package app.omapasswd.android.ui

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.size
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.performClick
import androidx.compose.ui.unit.dp
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import org.junit.Assert.assertThrows
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.annotation.Config

/** As verificações de acessibilidade ligadas nos testes de UI de fato pegam um problema (tarefa 8.2). */
@RunWith(AndroidJUnit4::class)
@Config(qualifiers = PHONE)
class AccessibilityChecksTest {
    @get:Rule val compose = createComposeRule()

    @Before
    fun accessibilityChecks() {
        compose.accessibilityChecks()
    }

    @Test
    fun alvoPequenoSemRotuloFalha() {
        compose.setContent {
            Box(Modifier.fillMaxSize(), contentAlignment = androidx.compose.ui.Alignment.Center) {
                Box(Modifier.size(10.dp).background(Color.Gray).clickable { }.testTag("x"))
            }
        }
        val e = assertThrows(AssertionError::class.java) { compose.onNodeWithTag("x").performClick() }
        assertTrue(e.message!!, e.message!!.contains("sem rótulo"))
        assertTrue(e.message!!, e.message!!.contains("alvo menor que 48 dp"))
    }

    @Test
    fun botaoDeIconeComRotuloPassa() {
        compose.setContent {
            androidx.compose.material3.IconButton(onClick = {}, Modifier.testTag("x").semantics { contentDescription = "Copiar" }) {}
        }
        compose.onNodeWithTag("x").performClick()
    }
}
