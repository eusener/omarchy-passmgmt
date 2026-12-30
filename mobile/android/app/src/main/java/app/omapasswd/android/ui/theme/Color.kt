package app.omapasswd.android.ui.theme

import androidx.compose.material3.darkColorScheme
import androidx.compose.material3.lightColorScheme
import androidx.compose.runtime.Immutable
import androidx.compose.runtime.staticCompositionLocalOf
import androidx.compose.ui.graphics.Color

// A paleta verde-azulada dos mockups, usada quando o aparelho não oferece
// cores dinâmicas (D1). Gerada a partir das variáveis CSS dos mockups.

internal val LightColors = lightColorScheme(
    primary = Color(0xFF006A63),
    onPrimary = Color(0xFFFFFFFF),
    primaryContainer = Color(0xFF9DF2E8),
    onPrimaryContainer = Color(0xFF00504A),
    secondary = Color(0xFF4A6360),
    onSecondary = Color(0xFFFFFFFF),
    secondaryContainer = Color(0xFFCCE8E4),
    onSecondaryContainer = Color(0xFF324B48),
    tertiary = Color(0xFF47617A),
    onTertiary = Color(0xFFFFFFFF),
    tertiaryContainer = Color(0xFFCEE5FF),
    onTertiaryContainer = Color(0xFF2F4961),
    error = Color(0xFFBA1A1A),
    onError = Color(0xFFFFFFFF),
    errorContainer = Color(0xFFFFDAD6),
    onErrorContainer = Color(0xFF93000A),
    surface = Color(0xFFF4FBF9),
    onSurface = Color(0xFF161D1C),
    onSurfaceVariant = Color(0xFF3F4947),
    surfaceDim = Color(0xFFD5DBD9),
    surfaceBright = Color(0xFFF4FBF9),
    surfaceContainerLowest = Color(0xFFFFFFFF),
    surfaceContainerLow = Color(0xFFEFF5F3),
    surfaceContainer = Color(0xFFE9EFED),
    surfaceContainerHigh = Color(0xFFE3EAE7),
    surfaceContainerHighest = Color(0xFFDDE4E2),
    outline = Color(0xFF6F7977),
    outlineVariant = Color(0xFFBEC9C6),
    inverseSurface = Color(0xFF2B3231),
    inverseOnSurface = Color(0xFFECF2F0),
    inversePrimary = Color(0xFF81D5CC),
    scrim = Color(0xFF000000),
    background = Color(0xFFF4FBF9),
    onBackground = Color(0xFF161D1C),
)

internal val DarkColors = darkColorScheme(
    primary = Color(0xFF81D5CC),
    onPrimary = Color(0xFF003733),
    primaryContainer = Color(0xFF00504A),
    onPrimaryContainer = Color(0xFF9DF2E8),
    secondary = Color(0xFFB1CCC8),
    onSecondary = Color(0xFF1C3532),
    secondaryContainer = Color(0xFF324B48),
    onSecondaryContainer = Color(0xFFCCE8E4),
    tertiary = Color(0xFFAFC9E7),
    onTertiary = Color(0xFF17324A),
    tertiaryContainer = Color(0xFF2F4961),
    onTertiaryContainer = Color(0xFFCEE5FF),
    error = Color(0xFFFFB4AB),
    onError = Color(0xFF690005),
    errorContainer = Color(0xFF93000A),
    onErrorContainer = Color(0xFFFFDAD6),
    surface = Color(0xFF0E1514),
    onSurface = Color(0xFFDDE4E2),
    onSurfaceVariant = Color(0xFFBEC9C6),
    surfaceDim = Color(0xFF0E1514),
    surfaceBright = Color(0xFF343A39),
    surfaceContainerLowest = Color(0xFF090F0F),
    surfaceContainerLow = Color(0xFF161D1C),
    surfaceContainer = Color(0xFF1A2120),
    surfaceContainerHigh = Color(0xFF252B2A),
    surfaceContainerHighest = Color(0xFF303635),
    outline = Color(0xFF899391),
    outlineVariant = Color(0xFF3F4947),
    inverseSurface = Color(0xFFDDE4E2),
    inverseOnSurface = Color(0xFF2B3231),
    inversePrimary = Color(0xFF006A63),
    scrim = Color(0xFF000000),
    background = Color(0xFF0E1514),
    onBackground = Color(0xFFDDE4E2),
)

/** O fundo e o desenho do ícone de um item. */
@Immutable
data class HueColors(val container: Color, val content: Color)

/**
 * Cores que o Material 3 não tem: avisos (âmbar) e os matizes dos ícones por
 * contexto. O matiz neutro usa `secondaryContainer`, do tema.
 */
@Immutable
data class ExtraColors(
    val warn: Color,
    val onWarn: Color,
    val warnContainer: Color,
    val onWarnContainer: Color,
    val blue: HueColors,
    val green: HueColors,
    val purple: HueColors,
    val yellow: HueColors,
    val cyan: HueColors,
    val red: HueColors,
)

internal val LightExtra = ExtraColors(
    warn = Color(0xFF8B5000),
    onWarn = Color(0xFFFFFFFF),
    warnContainer = Color(0xFFFFDCBE),
    onWarnContainer = Color(0xFF2D1600),
    blue = HueColors(Color(0xFFDBEAFE), Color(0xFF1D4ED8)),
    green = HueColors(Color(0xFFDCFCE7), Color(0xFF15803D)),
    purple = HueColors(Color(0xFFF3E8FF), Color(0xFF7E22CE)),
    yellow = HueColors(Color(0xFFFEF9C3), Color(0xFFA16207)),
    cyan = HueColors(Color(0xFFCFFAFE), Color(0xFF0E7490)),
    red = HueColors(Color(0xFFFFE4E6), Color(0xFFBE123C)),
)

internal val DarkExtra = ExtraColors(
    warn = Color(0xFFFFB871),
    onWarn = Color(0xFF4A2800),
    warnContainer = Color(0xFF6A3C00),
    onWarnContainer = Color(0xFFFFDCBE),
    blue = HueColors(Color(0xFF1C2B4A), Color(0xFF93C5FD)),
    green = HueColors(Color(0xFF183525), Color(0xFF86EFAC)),
    purple = HueColors(Color(0xFF331F49), Color(0xFFD8B4FE)),
    yellow = HueColors(Color(0xFF3D2D1A), Color(0xFFFDE047)),
    cyan = HueColors(Color(0xFF18333B), Color(0xFF67E8F9)),
    red = HueColors(Color(0xFF461B29), Color(0xFFFDA4AF)),
)

val LocalExtraColors = staticCompositionLocalOf { LightExtra }
