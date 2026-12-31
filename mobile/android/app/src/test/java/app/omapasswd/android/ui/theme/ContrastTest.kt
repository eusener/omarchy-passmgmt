package app.omapasswd.android.ui.theme

import java.io.File
import javax.imageio.ImageIO
import androidx.compose.ui.unit.IntSize
import app.omapasswd.android.ui.components.frameBackdrop
import app.omapasswd.android.ui.components.CORNER
import app.omapasswd.android.ui.components.GLOW
import app.omapasswd.android.ui.components.BackdropColors
import androidx.compose.material3.ColorScheme
import androidx.compose.material3.darkColorScheme
import androidx.compose.material3.lightColorScheme
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.luminance
import app.omapasswd.android.ui.components.Relief
import app.omapasswd.android.ui.components.backdropColors
import app.omapasswd.android.ui.components.cardLayer
import app.omapasswd.android.ui.components.hueColors
import app.omapasswd.android.ui.components.panelCardLayer
import app.omapasswd.android.ui.components.panelLayer
import app.omapasswd.ffi.IconHue
import org.junit.Assert.assertEquals
import org.junit.Test

/** O contraste de cada par de cores usado nas telas, no pior ponto do fundo (D4). */
class ContrastTest {
    private class Pair(val what: String, val over: Color, val under: Color, val min: Double)

    private fun ratio(a: Color, b: Color): Double {
        val (hi, lo) = listOf(a.luminance(), b.luminance()).sortedDescending()
        return (hi + 0.05) / (lo + 0.05)
    }

    /** O cinza de um tom (L* do CIELAB), como os papéis do Material You. */
    private fun tone(t: Int): Color {
        val y = if (t > 8) Math.pow((t + 16) / 116.0, 3.0) else t / 903.3
        val v = if (y <= 0.0031308) 12.92 * y else 1.055 * Math.pow(y, 1 / 2.4) - 0.055
        return Color(v.toFloat(), v.toFloat(), v.toFloat())
    }

    private fun gray(dark: Boolean): ColorScheme = if (dark) {
        darkColorScheme(
            primary = tone(80), onPrimary = tone(20), primaryContainer = tone(30), onPrimaryContainer = tone(90),
            secondary = tone(80), onSecondary = tone(20), secondaryContainer = tone(30), onSecondaryContainer = tone(90),
            tertiary = tone(80), onTertiary = tone(20), tertiaryContainer = tone(30), onTertiaryContainer = tone(90),
            error = tone(80), onError = tone(20), errorContainer = tone(30), onErrorContainer = tone(90),
            background = tone(6), onBackground = tone(90), surface = tone(6), onSurface = tone(90), onSurfaceVariant = tone(80),
            surfaceContainerLowest = tone(4), surfaceContainerLow = tone(10), surfaceContainer = tone(12),
            surfaceContainerHigh = tone(17), surfaceContainerHighest = tone(22), outline = tone(60),
        )
    } else {
        lightColorScheme(
            primary = tone(40), onPrimary = tone(100), primaryContainer = tone(90), onPrimaryContainer = tone(30),
            secondary = tone(40), onSecondary = tone(100), secondaryContainer = tone(90), onSecondaryContainer = tone(30),
            tertiary = tone(40), onTertiary = tone(100), tertiaryContainer = tone(90), onTertiaryContainer = tone(30),
            error = tone(40), onError = tone(100), errorContainer = tone(90), onErrorContainer = tone(30),
            background = tone(98), onBackground = tone(10), surface = tone(98), onSurface = tone(10), onSurfaceVariant = tone(30),
            surfaceContainerLowest = tone(100), surfaceContainerLow = tone(96), surfaceContainer = tone(94),
            surfaceContainerHigh = tone(92), surfaceContainerHighest = tone(90), outline = tone(50),
        )
    }

    private val reliefs = listOf(Relief.REST, Relief.FOCUS, Relief.ENTRY, Relief.LOCKED, Relief.WIDE)

    private val image by lazy { ImageIO.read(File("src/main/res/drawable-nodpi/vault.jpg")) }

    private fun points(view: IntSize, relief: Relief, colors: BackdropColors): List<Color> {
        val frame = frameBackdrop(view, IntSize(image.width, image.height), relief)
        return (0 until view.height step 6).flatMap { y ->
            (0 until view.width step 6).map { x ->
                val px = ((x - frame.offset.x) * image.width / frame.size.width).coerceIn(0, image.width - 1)
                val py = ((y - frame.offset.y) * image.height / frame.size.height).coerceIn(0, image.height - 1)
                val fx = x / view.width.toFloat()
                val fy = y / view.height.toFloat()
                val fade = ((fy - relief.fadeFrom) / (relief.fadeTo - relief.fadeFrom)).coerceIn(0f, 1f)
                val gray = (image.getRGB(px, py) shr 8 and 0xFF) / 255f
                colors.at(gray, relief.strength * (1f - fade * (1f - relief.rest)), GLOW.at(fx, fy), CORNER.at(fx, fy))
            }
        }
    }

    private fun pairs(c: ColorScheme, x: ExtraColors): List<Pair> = buildList {
        val texts = listOf("onSurface" to c.onSurface, "onSurfaceVariant" to c.onSurfaceVariant, "primary" to c.primary, "error" to c.error)
        val backdrop = backdropColors(c)
        // A tela de verdade, ponto a ponto: a imagem enquadrada, a máscara e as duas luzes.
        for (view in listOf(IntSize(412, 915), IntSize(915, 412), IntSize(1280, 800))) for (relief in reliefs) {
            val under = points(view, relief, backdrop)
            texts.forEach { (n, color) -> add(Pair("$n no fundo ($view, $relief)", color, under.minBy { ratio(color, it) }, 4.5)) }
        }
        for ((where, under) in listOf("cartão" to c.cardLayer, "painel" to c.panelLayer, "cartão no painel" to c.panelCardLayer, "nota" to c.surfaceContainerHigh)) {
            texts.forEach { (n, color) -> add(Pair("$n em $where", color, under, 4.5)) }
        }
        add(Pair("texto do campo", c.onSurface, c.surfaceContainerHighest, 4.5))
        add(Pair("rótulo do campo", c.onSurfaceVariant, c.surfaceContainerHighest, 4.5))
        add(Pair("rótulo do campo com foco", c.primary, c.surfaceContainerHighest, 4.5))
        add(Pair("rótulo do campo com erro", c.error, c.surfaceContainerHighest, 4.5))
        add(Pair("borda de foco", c.primary, c.surfaceContainerHighest, 3.0))
        add(Pair("borda de erro", c.error, c.surfaceContainerHighest, 3.0))
        add(Pair("botão", c.onPrimary, c.primary, 4.5))
        add(Pair("botão tonal, filtro, aba e item escolhido", c.onSecondaryContainer, c.secondaryContainer, 4.5))
        add(Pair("título do item escolhido", c.onSurface, c.secondaryContainer, 4.5))
        add(Pair("detalhe do item escolhido", c.onSurfaceVariant, c.secondaryContainer, 4.5))
        add(Pair("selo do cadeado e inicial da conta", c.onPrimaryContainer, c.primaryContainer, 4.5))
        add(Pair("vazadas e alerta", c.onErrorContainer, c.errorContainer, 4.5))
        add(Pair("aviso", x.onWarnContainer, x.warnContainer, 4.5))
        add(Pair("sem 2FA, cadeado das abas e inicial da pessoa", c.onTertiaryContainer, c.tertiaryContainer, 4.5))
        for (hue in IconHue.entries) hueColors(hue, c, x).let { add(Pair("ícone $hue", it.content, it.container, 3.0)) }
    }

    private fun check(c: ColorScheme, x: ExtraColors) = assertEquals(
        emptyList<String>(),
        pairs(c, x).filter { ratio(it.over, it.under) < it.min }.map { "%s: %.2f".format(it.what, ratio(it.over, it.under)) },
    )

    @Test fun paletaClara() = check(LightColors, LightExtra)

    @Test fun paletaEscura() = check(DarkColors, DarkExtra)

    @Test fun coresDoAparelhoClaras() = check(gray(dark = false), LightExtra)

    @Test fun coresDoAparelhoEscuras() = check(gray(dark = true), DarkExtra)
}
