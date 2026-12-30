package app.omapasswd.android.ui.components

import androidx.compose.ui.graphics.CompositingStrategy
import androidx.compose.ui.graphics.graphicsLayer
import kotlin.math.hypot
import androidx.compose.ui.graphics.drawscope.scale
import androidx.compose.ui.graphics.drawscope.DrawScope
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.material3.ColorScheme
import androidx.compose.material3.MaterialTheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.Immutable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.ColorFilter
import androidx.compose.ui.graphics.ColorMatrix
import androidx.compose.ui.graphics.FilterQuality
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.compositeOver
import androidx.compose.ui.graphics.lerp
import androidx.compose.ui.graphics.luminance
import androidx.compose.ui.res.imageResource
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.IntSize
import androidx.compose.ui.unit.toIntSize
import app.omapasswd.android.R
import kotlin.math.max
import kotlin.math.roundToInt

internal val ColorScheme.isDark get() = background.luminance() < 0.5f

/**
 * Como o fundo aparece numa tela (D4), com as medidas dos mockups: a força do
 * desenho, onde fica o volante e o tamanho da imagem em relação ao lado maior
 * da tela. De [fadeFrom] a [fadeTo] da altura da tela, a força cai para [rest]
 * do que era: o desenho aparece no alto e descansa atrás do conteúdo.
 */
@Immutable
data class Relief(
    val strength: Float,
    val rest: Float,
    val x: Float = 0.76f,
    val y: Float = 0.275f,
    val zoom: Float = 1.82f,
    val fadeFrom: Float = 0.17f,
    val fadeTo: Float = 0.64f,
) {
    companion object {
        /** Os passos da entrada e os avisos de tela cheia. */
        val ENTRY = Relief(0.70f, 0.30f, x = 0.68f, y = 0.31f, zoom = 1.57f, fadeFrom = 0.50f, fadeTo = 0.91f)

        /** Cofre travado: o cubo do volante fica atrás do cadeado. */
        val LOCKED = Relief(0.88f, 0.25f, x = 0.50f, y = 0.18f, zoom = 1.66f, fadeFrom = 0.35f, fadeTo = 0.74f)

        /** Item sozinho na tela, Gerador e Segurança. */
        val FOCUS = Relief(0.72f, 0.45f)

        /** Lista, Ajustes, edição e as demais. */
        val REST = Relief(0.44f, 0.60f)

        /** A lista com o detalhe ao lado. */
        val WIDE = Relief(0.80f, 0.60f, x = 0.75f, y = 0.45f, zoom = 1.60f, fadeFrom = 0.60f, fadeTo = 1f)
    }
}

/** Onde a imagem do fundo é desenhada, em pixels. */
data class Frame(val offset: IntOffset, val size: IntSize)

/** Põe o centro da [image], o volante, onde [relief] pede, sem nunca descobrir uma borda da [view]. */
fun frameBackdrop(view: IntSize, image: IntSize, relief: Relief): Frame {
    val cover = max(view.width / image.width.toFloat(), view.height / image.height.toFloat())
    val scale = max(cover, relief.zoom * max(view.width, view.height) / max(image.width, image.height))
    val w = image.width * scale
    val h = image.height * scale
    val x = (view.width * relief.x - w / 2).coerceIn(view.width - w, 0f)
    val y = (view.height * relief.y - h / 2).coerceIn(view.height - h, 0f)
    return Frame(IntOffset(x.roundToInt(), y.roundToInt()), IntSize(w.roundToInt(), h.roundToInt()))
}

/**
 * As cores do fundo, todas saídas do tema (inclusive as dinâmicas). O cinza da
 * imagem vai de [low] a [high]; [glow] é a luz do alto, à esquerda, e [corner],
 * a segunda, embaixo à direita.
 */
@Immutable
data class BackdropColors(val base: Color, val low: Color, val high: Color, val glow: Color, val corner: Color) {
    /** A cor de um ponto: [gray] da imagem, força do desenho e as duas luzes, de 0 a 1. */
    fun at(gray: Float, strength: Float, glow: Float, corner: Float): Color {
        val image = Color(
            red = low.red + (high.red - low.red) * gray,
            green = low.green + (high.green - low.green) * gray,
            blue = low.blue + (high.blue - low.blue) * gray,
        )
        val drawn = image.copy(alpha = strength).compositeOver(base)
        return this.corner.dim(corner).compositeOver(this.glow.dim(glow).compositeOver(drawn))
    }

    private fun Color.dim(amount: Float) = copy(alpha = alpha * amount)
}

fun backdropColors(scheme: ColorScheme): BackdropColors = if (scheme.isDark) {
    BackdropColors(
        base = scheme.background,
        low = Color.Black,
        high = lerp(Color.Black, scheme.primary, 0.44f),
        glow = scheme.onPrimaryContainer.copy(alpha = 0.16f),
        corner = Color.Black.copy(alpha = 0.44f),
    )
} else {
    BackdropColors(
        base = scheme.background,
        low = lerp(scheme.surfaceContainerHighest, scheme.primary, 0.28f),
        high = scheme.surfaceContainerLowest,
        glow = scheme.surfaceContainerLowest.copy(alpha = 0.88f),
        corner = scheme.primary.copy(alpha = 0.10f),
    )
}

/**
 * A camada mais funda do app: a porta de cofre de ponta a ponta, com a luz
 * ambiente vindo do alto à esquerda. A mudança de [relief] é animada, a menos
 * que as animações do sistema estejam desligadas; parado, nada é redesenhado.
 * A imagem vem de `desktop/tools/backdrop`.
 */
@Composable
fun Backdrop(relief: Relief, modifier: Modifier = Modifier) {
    val scheme = MaterialTheme.colorScheme
    val colors = remember(scheme) { backdropColors(scheme) }
    val tint = remember(colors) { ColorFilter.colorMatrix(grayBetween(colors.low, colors.high)) }
    val image = ImageBitmap.imageResource(R.drawable.vault)
    val strength by animateFloatAsState(relief.strength, label = "strength")
    val rest by animateFloatAsState(relief.rest, label = "rest")
    val x by animateFloatAsState(relief.x, label = "x")
    val y by animateFloatAsState(relief.y, label = "y")
    val zoom by animateFloatAsState(relief.zoom, label = "zoom")
    val fadeFrom by animateFloatAsState(relief.fadeFrom, label = "fadeFrom")
    val fadeTo by animateFloatAsState(relief.fadeTo, label = "fadeTo")
    Spacer(
        // Numa camada própria: rolar a lista só copia o fundo pronto, em vez de refazê-lo a cada quadro.
        modifier.fillMaxSize().graphicsLayer { compositingStrategy = CompositingStrategy.Offscreen }.drawBehind {
            val frame = frameBackdrop(size.toIntSize(), IntSize(image.width, image.height), Relief(strength, rest, x, y, zoom))
            drawRect(colors.base)
            drawImage(
                image,
                dstOffset = frame.offset,
                dstSize = frame.size,
                alpha = strength,
                colorFilter = tint,
                filterQuality = FilterQuality.Medium,
            )
            // Cobrir com a cor de base equivale a baixar a força da imagem.
            drawRect(
                Brush.verticalGradient(
                    fadeFrom to colors.base.copy(alpha = 0f),
                    fadeTo to colors.base.copy(alpha = 1f - rest),
                ),
            )
            light(colors.glow, GLOW)
            light(colors.corner, CORNER)
        },
    )
}

/** Uma luz oval: o centro e os raios, em frações da tela. */
internal data class Light(val x: Float, val y: Float, val rx: Float, val ry: Float) {
    /** Quanto dela chega num ponto da tela, de 0 a 1. */
    fun at(px: Float, py: Float) = (1f - hypot((px - x) / rx, (py - y) / ry)).coerceAtLeast(0f)
}

internal val GLOW = Light(0.08f, -0.04f, 0.90f, 0.56f)
internal val CORNER = Light(1f, 1.04f, 0.80f, 0.48f)

private fun DrawScope.light(color: Color, light: Light) {
    val center = Offset(size.width * light.x, size.height * light.y)
    val radius = size.width * light.rx
    scale(1f, size.height * light.ry / radius, center) {
        drawCircle(Brush.radialGradient(listOf(color, color.copy(alpha = 0f)), center, radius), radius, center)
    }
}

/** Leva o cinza da imagem (0 a 1) para a faixa entre [low] e [high]. */
private fun grayBetween(low: Color, high: Color) = ColorMatrix(
    floatArrayOf(
        high.red - low.red, 0f, 0f, 0f, low.red * 255f,
        high.green - low.green, 0f, 0f, 0f, low.green * 255f,
        high.blue - low.blue, 0f, 0f, 0f, low.blue * 255f,
        0f, 0f, 0f, 1f, 0f,
    ),
)
