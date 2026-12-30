package app.omapasswd.android.ui.theme

import androidx.compose.material3.Typography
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

/**
 * A escala: 12, 14, 16, 20, 24 e 32 sp, com alturas de linha múltiplas de 4. O
 * título da tela e os nomes têm mais peso; o texto de apoio fica no normal.
 */
internal val AppTypography = Typography().run {
    Typography(
        displayLarge = displayLarge.copy(fontFamily = RobotoFlex),
        displayMedium = displayMedium.copy(fontFamily = RobotoFlex),
        displaySmall = displaySmall.copy(fontFamily = RobotoFlex),
        headlineLarge = headlineLarge.copy(fontFamily = RobotoFlex),
        headlineMedium = headlineMedium.copy(fontFamily = RobotoFlex, fontWeight = FontWeight.SemiBold, fontSize = 32.sp, lineHeight = 40.sp),
        headlineSmall = headlineSmall.copy(fontFamily = RobotoFlex, fontWeight = FontWeight.SemiBold),
        titleLarge = titleLarge.copy(fontFamily = RobotoFlex, fontWeight = FontWeight.SemiBold, fontSize = 20.sp, lineHeight = 28.sp),
        titleMedium = titleMedium.copy(fontFamily = RobotoFlex),
        titleSmall = titleSmall.copy(fontFamily = RobotoFlex),
        bodyLarge = bodyLarge.copy(fontFamily = RobotoFlex),
        bodyMedium = bodyMedium.copy(fontFamily = RobotoFlex),
        bodySmall = bodySmall.copy(fontFamily = RobotoFlex),
        labelLarge = labelLarge.copy(fontFamily = RobotoFlex),
        labelMedium = labelMedium.copy(fontFamily = RobotoFlex),
        labelSmall = labelSmall.copy(fontFamily = RobotoFlex, fontSize = 12.sp),
    )
}
