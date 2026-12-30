package app.omapasswd.android.ui.components

import androidx.compose.foundation.Image
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.material3.ColorScheme
import androidx.compose.material3.MaterialTheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.remember
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.drawWithContent
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.ColorFilter
import androidx.compose.ui.graphics.ColorMatrix
import androidx.compose.ui.graphics.lerp
import androidx.compose.ui.graphics.luminance
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.res.painterResource
import app.omapasswd.android.R

private val ColorScheme.isDark get() = background.luminance() < 0.5f

/** Os cartões, uma camada acima do fundo: mais claros que ele nos dois temas. */
val ColorScheme.cardLayer: Color get() = if (isDark) surfaceContainer else surfaceContainerLowest

/**
 * A camada mais funda do app: a porta de cofre de ponta a ponta, nas cores do
 * tema (inclusive as dinâmicas), com a luz ambiente vindo de cima à esquerda.
 * As cores ficam entre superfícies do Material, sobre as quais o texto já é
 * legível. [relief] é a força do desenho: inteira nas telas de entrada, fraca
 * atrás do cofre aberto. A imagem vem de `desktop/tools/backdrop`.
 */
@Composable
fun Backdrop(relief: Float, modifier: Modifier = Modifier) {
    val scheme = MaterialTheme.colorScheme
    val (low, high) = remember(scheme) {
        if (scheme.isDark) {
            scheme.surfaceContainerLowest to lerp(scheme.surfaceContainerHigh, scheme.primary, 0.08f)
        } else {
            scheme.surfaceContainerHigh to scheme.surfaceContainerLowest
        }
    }
    val tint = remember(low, high) { ColorFilter.colorMatrix(grayBetween(low, high)) }
    Box(
        modifier.fillMaxSize().drawWithContent {
            drawRect(scheme.background)
            drawContent()
            // Longe da luz, o fundo volta à cor lisa do tema.
            drawRect(
                Brush.radialGradient(
                    0f to Color.Transparent,
                    1f to scheme.background.copy(alpha = 0.80f),
                    center = Offset(size.width * 0.10f, -size.height * 0.05f),
                    radius = size.maxDimension * 0.90f,
                ),
            )
        },
    ) {
        Image(
            painterResource(R.drawable.vault),
            contentDescription = null,
            modifier = Modifier.fillMaxSize(),
            contentScale = ContentScale.Crop,
            alpha = relief,
            colorFilter = tint,
        )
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
