package app.omapasswd.android.ui.theme

import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Shapes
import androidx.compose.ui.unit.dp

/** Os espaços da grade. `GridTest` recusa medidas fora dos múltiplos de 4. */
object Spacing {
    val xs = 4.dp
    val sm = 8.dp
    val md = 12.dp
    val lg = 16.dp
    val xl = 24.dp
    val xxl = 32.dp
    val xxxl = 48.dp
}

/** Cantos: 8 nos chips, 12 no ícone de 40, 16 nos campos e 28 nos destaques. */
internal val AppShapes = Shapes(
    extraSmall = RoundedCornerShape(8.dp),
    small = RoundedCornerShape(8.dp),
    medium = RoundedCornerShape(12.dp),
    large = RoundedCornerShape(16.dp),
    extraLarge = RoundedCornerShape(28.dp),
)

private val Card = RoundedCornerShape(24.dp)

/** O canto dos cartões, 24 dp: o Material não tem esse degrau. */
@Suppress("UnusedReceiverParameter")
val Shapes.card: RoundedCornerShape get() = Card
