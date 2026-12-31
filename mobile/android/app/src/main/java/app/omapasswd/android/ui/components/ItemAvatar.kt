package app.omapasswd.android.ui.components

import androidx.compose.ui.platform.testTag
import androidx.annotation.DrawableRes
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.size
import androidx.compose.material3.ColorScheme
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Shape
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import app.omapasswd.android.R
import app.omapasswd.android.ui.theme.ExtraColors
import app.omapasswd.android.ui.theme.HueColors
import app.omapasswd.android.ui.theme.extraColors
import app.omapasswd.ffi.IconHue
import app.omapasswd.ffi.IconSymbol
import app.omapasswd.ffi.ItemIcon

/** O desenho de cada símbolo, gerado por `tools/lucide.py`. */
@DrawableRes
fun symbolDrawable(symbol: IconSymbol): Int = when (symbol) {
    IconSymbol.BITCOIN -> R.drawable.ctx_bitcoin
    IconSymbol.LANDMARK -> R.drawable.ctx_landmark
    IconSymbol.SCALE -> R.drawable.ctx_scale
    IconSymbol.CODE -> R.drawable.ctx_code
    IconSymbol.SERVER -> R.drawable.ctx_server
    IconSymbol.DATABASE -> R.drawable.ctx_database
    IconSymbol.ROUTER -> R.drawable.ctx_router
    IconSymbol.SPARKLES -> R.drawable.ctx_sparkles
    IconSymbol.BRIEFCASE -> R.drawable.ctx_briefcase
    IconSymbol.MAIL -> R.drawable.ctx_mail
    IconSymbol.MESSAGE_CIRCLE -> R.drawable.ctx_message_circle
    IconSymbol.PLAY -> R.drawable.ctx_play
    IconSymbol.MUSIC -> R.drawable.ctx_music
    IconSymbol.GAMEPAD2 -> R.drawable.ctx_gamepad_2
    IconSymbol.CAMERA -> R.drawable.ctx_camera
    IconSymbol.PALETTE -> R.drawable.ctx_palette
    IconSymbol.CLOUD -> R.drawable.ctx_cloud
    IconSymbol.UTENSILS -> R.drawable.ctx_utensils
    IconSymbol.SHOPPING_BAG -> R.drawable.ctx_shopping_bag
    IconSymbol.PACKAGE -> R.drawable.ctx_package
    IconSymbol.PLANE -> R.drawable.ctx_plane
    IconSymbol.CAR -> R.drawable.ctx_car
    IconSymbol.HEART_PULSE -> R.drawable.ctx_heart_pulse
    IconSymbol.DUMBBELL -> R.drawable.ctx_dumbbell
    IconSymbol.PAW_PRINT -> R.drawable.ctx_paw_print
    IconSymbol.GRADUATION_CAP -> R.drawable.ctx_graduation_cap
    IconSymbol.NEWSPAPER -> R.drawable.ctx_newspaper
    IconSymbol.TICKET -> R.drawable.ctx_ticket
    IconSymbol.ZAP -> R.drawable.ctx_zap
    IconSymbol.SMARTPHONE -> R.drawable.ctx_smartphone
    IconSymbol.BELL_RING -> R.drawable.ctx_bell_ring
    IconSymbol.KEY_ROUND -> R.drawable.ctx_key_round
    IconSymbol.CREDIT_CARD -> R.drawable.ctx_credit_card
    IconSymbol.FILE_TEXT -> R.drawable.ctx_file_text
    IconSymbol.ID_CARD -> R.drawable.ctx_id_card
    IconSymbol.WIFI -> R.drawable.ctx_wifi
    IconSymbol.TERMINAL -> R.drawable.ctx_terminal
}

fun hueColors(hue: IconHue, scheme: ColorScheme, extra: ExtraColors): HueColors = when (hue) {
    IconHue.BLUE -> extra.blue
    IconHue.GREEN -> extra.green
    IconHue.PURPLE -> extra.purple
    IconHue.YELLOW -> extra.yellow
    IconHue.CYAN -> extra.cyan
    IconHue.RED -> extra.red
    IconHue.NEUTRAL -> HueColors(scheme.secondaryContainer, scheme.onSecondaryContainer)
}

/** Só para os testes acharem o desenho: o leitor de tela não o recebe. */
internal fun iconTag(icon: ItemIcon) = "icon:${icon.symbol}:${icon.hue}"

/** O ícone de um item na lista, em Segurança e na Lixeira. O leitor de tela não o lê. */
@Composable
fun ItemAvatar(icon: ItemIcon) = Avatar(symbolDrawable(icon.symbol), icon.hue, 40.dp, MaterialTheme.shapes.medium, Modifier.testTag(iconTag(icon)))

/** O mesmo ícone, no alto do detalhe. */
@Composable
fun LargeItemAvatar(icon: ItemIcon) = Avatar(symbolDrawable(icon.symbol), icon.hue, 64.dp, MaterialTheme.shapes.large, Modifier.testTag(iconTag(icon)))

/** O quadrado colorido com um desenho do Lucide ocupando metade dele. */
@Composable
fun Avatar(@DrawableRes drawable: Int, hue: IconHue, size: Dp, shape: Shape, modifier: Modifier = Modifier) {
    val colors = hueColors(hue, MaterialTheme.colorScheme, MaterialTheme.extraColors)
    Box(modifier.size(size).clip(shape).background(colors.container), contentAlignment = Alignment.Center) {
        Icon(painterResource(drawable), contentDescription = null, tint = colors.content, modifier = Modifier.size(size / 2))
    }
}
