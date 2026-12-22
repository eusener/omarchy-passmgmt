package app.omapasswd.android.ui.components

import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.ime
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.layout.findRootCoordinates
import androidx.compose.ui.layout.layout
import androidx.compose.ui.layout.onGloballyPositioned
import androidx.compose.ui.layout.positionInRoot
import androidx.compose.ui.unit.offset

/**
 * Termina a área no topo do teclado, quando ele está aberto. Ao contrário de
 * `imePadding`, desconta o que há abaixo da área: dentro das abas, ela já
 * termina acima da barra de navegação, que o teclado também cobre.
 */
@Composable
fun Modifier.aboveKeyboard(): Modifier {
    val ime = WindowInsets.ime
    var below by remember { mutableIntStateOf(0) }
    return onGloballyPositioned {
        below = it.findRootCoordinates().size.height - (it.positionInRoot().y.toInt() + it.size.height)
    }.layout { measurable, constraints ->
        val lift = (ime.getBottom(this) - below).coerceAtLeast(0)
        val placeable = measurable.measure(constraints.offset(vertical = -lift))
        layout(placeable.width, placeable.height + lift) { placeable.place(0, 0) }
    }
}
