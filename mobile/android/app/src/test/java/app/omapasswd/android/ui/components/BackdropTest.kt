package app.omapasswd.android.ui.components

import androidx.compose.runtime.snapshots.Snapshot
import androidx.compose.runtime.mutableStateOf
import org.junit.Assert.assertFalse
import androidx.compose.ui.test.ExperimentalTestApi
import androidx.compose.ui.MotionDurationScale
import androidx.compose.ui.semantics.SemanticsProperties
import androidx.compose.ui.test.SemanticsMatcher
import androidx.compose.foundation.layout.Box
import androidx.compose.runtime.getValue
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.asAndroidBitmap
import androidx.compose.ui.test.captureToImage
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.compose.ui.test.onRoot
import androidx.compose.ui.unit.IntSize
import androidx.test.ext.junit.runners.AndroidJUnit4
import app.omapasswd.android.ui.PHONE
import app.omapasswd.android.ui.theme.OmapasswdTheme
import kotlin.math.abs
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotEquals
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode

private val ALL = listOf(Relief.ENTRY, Relief.LOCKED, Relief.FOCUS, Relief.REST, Relief.WIDE)

@RunWith(AndroidJUnit4::class)
@GraphicsMode(GraphicsMode.Mode.NATIVE)
@Config(qualifiers = PHONE)
class BackdropTest {
    @get:Rule val compose = createComposeRule()
    private val image = IntSize(1600, 1600)

    private fun wheel(f: Frame, view: IntSize) =
        Offset((f.offset.x + f.size.width / 2f) / view.width, (f.offset.y + f.size.height / 2f) / view.height)

    @Test
    fun aImagemCobreATelaSemDistorcer() {
        for (view in listOf(IntSize(390, 844), IntSize(844, 390), IntSize(1280, 800), IntSize(320, 640))) {
            for (relief in ALL) {
                val f = frameBackdrop(view, image, relief)
                assertTrue("$view: $f", f.offset.x <= 0 && f.offset.y <= 0)
                assertTrue("$view: $f", f.offset.x + f.size.width >= view.width && f.offset.y + f.size.height >= view.height)
                val stretch = (f.size.width / f.size.height.toFloat()) / (image.width / image.height.toFloat())
                assertTrue("$view: $stretch", abs(stretch - 1f) < 0.01f)
            }
        }
    }

    @Test
    fun oVolanteFicaNoAltoADireita() {
        for (view in listOf(IntSize(390, 844), IntSize(844, 390), IntSize(1280, 800))) {
            val at = wheel(frameBackdrop(view, image, Relief.REST), view)
            assertTrue("$view: $at", abs(at.x - 0.76f) <= 0.05f && abs(at.y - 0.275f) <= 0.05f)
            val locked = wheel(frameBackdrop(view, image, Relief.LOCKED), view)
            assertTrue("$view: $locked", abs(locked.x - 0.5f) <= 0.05f)
        }
    }

    private var draws = 0
    private var relief by mutableStateOf(Relief.ENTRY)

    private fun show() = compose.setContent {
        OmapasswdTheme(dynamicColor = false) { Box(Modifier.drawBehind { draws++ }) { Backdrop(relief) } }
    }

    private fun pixels(): IntArray {
        val b = compose.onRoot().captureToImage().asAndroidBitmap()
        return IntArray(b.width * b.height).also { b.getPixels(it, 0, b.width, 0, 0, b.width, b.height) }
    }

    @Test
    fun semNoParaOLeitorDeTela() {
        show()
        val nodes = compose.onAllNodes(SemanticsMatcher("tem conteúdo") { n ->
            listOf(SemanticsProperties.ContentDescription, SemanticsProperties.Text, SemanticsProperties.Role).any { it in n.config }
        }, useUnmergedTree = true)
        assertEquals(0, nodes.fetchSemanticsNodes().size)
    }

    @Test
    fun paradoNaoERedesenhado() {
        show()
        pixels()
        val before = draws
        assertTrue(before > 0)
        compose.mainClock.advanceTimeBy(5_000)
        pixels()
        assertEquals(before, draws)
    }

    @Test
    fun aTrocaEAnimada() {
        show()
        compose.waitForIdle()
        compose.mainClock.autoAdvance = false
        relief = Relief.REST
        repeat(3) { compose.mainClock.advanceTimeByFrame() }
        val middle = pixels()
        compose.mainClock.advanceTimeBy(5_000)
        assertNotEquals(middle.toList().hashCode(), pixels().toList().hashCode())
    }
}

/** Com as animações do sistema desligadas, o Compose passa a escala 0 para as animações. */
@OptIn(ExperimentalTestApi::class)
@RunWith(AndroidJUnit4::class)
@GraphicsMode(GraphicsMode.Mode.NATIVE)
@Config(qualifiers = PHONE)
class BackdropStillTest {
    @get:Rule val compose = createComposeRule(object : MotionDurationScale { override val scaleFactor = 0f })
    private var relief by mutableStateOf(Relief.ENTRY)

    @Test
    fun semAnimacoesATrocaEImediata() {
        compose.setContent { OmapasswdTheme(dynamicColor = false) { Backdrop(relief) } }
        val pixels = { compose.onRoot().captureToImage().asAndroidBitmap() }
        val entry = pixels()
        compose.mainClock.autoAdvance = false
        relief = Relief.REST
        Snapshot.sendApplyNotifications()
        repeat(4) { compose.mainClock.advanceTimeByFrame() }
        val next = pixels()
        assertFalse(entry.sameAs(next))
        compose.mainClock.advanceTimeBy(5_000)
        assertTrue(next.sameAs(pixels()))
    }
}
