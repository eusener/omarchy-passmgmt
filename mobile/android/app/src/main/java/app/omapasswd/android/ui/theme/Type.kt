package app.omapasswd.android.ui.theme

import androidx.compose.material3.Typography
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.Font
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontVariation
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.sp
import app.omapasswd.android.R

private val weights = listOf(FontWeight.Normal, FontWeight.Medium, FontWeight.SemiBold, FontWeight.Bold)

/** Roboto Flex, variável, embutida (D1). */
val RobotoFlex = FontFamily(
    weights.map { w -> Font(R.font.roboto_flex, w, variationSettings = FontVariation.Settings(FontVariation.weight(w.weight))) },
)

/** Roboto Mono, para senhas, códigos e chaves. */
val RobotoMono = FontFamily(
    weights.map { w -> Font(R.font.roboto_mono, w, variationSettings = FontVariation.Settings(FontVariation.weight(w.weight))) },
)

/** O mesmo estilo na fonte dos segredos, para campos de texto. */
val TextStyle.secret: TextStyle get() = copy(fontFamily = RobotoMono)

/**
 * A escala dos mockups: 12, 14, 16, 20, 24, 32 e 40 sp, com alturas de linha
 * múltiplas de 4. `headlineLarge` é o título de todas as telas; `displaySmall`,
 * só a chegada, o número de "Vazadas" e o código lido. `titleMedium` é o nome
 * de uma linha, e `titleSmall`, o de uma seção.
 */
internal val AppTypography = Typography().run {
    Typography(
        displayLarge = displayLarge.copy(fontFamily = RobotoFlex),
        displayMedium = displayMedium.copy(fontFamily = RobotoFlex),
        displaySmall = displaySmall.copy(fontFamily = RobotoFlex, fontWeight = FontWeight.Bold, fontSize = 40.sp, lineHeight = 48.sp, letterSpacing = (-0.6).sp),
        headlineLarge = headlineLarge.copy(fontFamily = RobotoFlex, fontWeight = FontWeight.Bold, fontSize = 32.sp, lineHeight = 40.sp, letterSpacing = (-0.6).sp),
        headlineMedium = headlineMedium.copy(fontFamily = RobotoFlex),
        headlineSmall = headlineSmall.copy(fontFamily = RobotoFlex, fontWeight = FontWeight.Medium),
        titleLarge = titleLarge.copy(fontFamily = RobotoFlex, fontWeight = FontWeight.SemiBold, fontSize = 20.sp, lineHeight = 28.sp),
        titleMedium = titleMedium.copy(fontFamily = RobotoFlex, fontWeight = FontWeight.SemiBold, letterSpacing = 0.sp),
        titleSmall = titleSmall.copy(fontFamily = RobotoFlex, fontWeight = FontWeight.Bold, letterSpacing = 0.sp),
        bodyLarge = bodyLarge.copy(fontFamily = RobotoFlex, letterSpacing = 0.sp),
        bodyMedium = bodyMedium.copy(fontFamily = RobotoFlex, letterSpacing = 0.sp),
        bodySmall = bodySmall.copy(fontFamily = RobotoFlex, letterSpacing = 0.sp),
        labelLarge = labelLarge.copy(fontFamily = RobotoFlex, letterSpacing = 0.sp),
        labelMedium = labelMedium.copy(fontFamily = RobotoFlex, letterSpacing = 0.sp),
        labelSmall = labelSmall.copy(fontFamily = RobotoFlex, fontSize = 12.sp),
    )
}
