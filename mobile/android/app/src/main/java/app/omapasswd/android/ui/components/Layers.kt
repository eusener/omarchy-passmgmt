package app.omapasswd.android.ui.components

import androidx.compose.foundation.layout.union
import androidx.compose.foundation.layout.safeDrawing
import androidx.compose.foundation.layout.only
import androidx.compose.foundation.layout.WindowInsetsSides
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.windowInsetsPadding
import androidx.annotation.DrawableRes
import androidx.compose.material3.IconButtonDefaults
import androidx.compose.material3.FilledTonalIconButton
import app.omapasswd.android.ui.theme.extraColors
import app.omapasswd.android.R
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.shape.CornerSize
import androidx.compose.foundation.selection.selectableGroup
import androidx.compose.foundation.selection.selectable
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.res.painterResource
import androidx.compose.material3.Icon
import androidx.compose.foundation.layout.size
import androidx.compose.ui.draw.clip
import androidx.compose.foundation.background
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.ui.graphics.lerp
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.RowScope
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.layout.wrapContentWidth
import androidx.compose.material3.ColorScheme
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.staticCompositionLocalOf
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import app.omapasswd.android.ui.theme.RobotoMono
import app.omapasswd.android.ui.theme.Spacing
import app.omapasswd.android.ui.theme.card

/** A largura máxima de formulários, opções, textos e do detalhe do item. */
val ReadingWidth = 640.dp

/** A dos passos de entrada e dos avisos de tela cheia. */
val EntryWidth = 560.dp

/** Os cartões, uma camada acima do fundo: mais claros que ele nos dois temas. */
val ColorScheme.cardLayer: Color get() = if (isDark) lerp(surfaceContainer, surfaceContainerHigh, 0.6f) else surfaceContainerLowest

/** O fio entre as linhas de um cartão. */
val ColorScheme.line: Color get() = lerp(surfaceContainerHighest, outlineVariant, 0.2f)

/** A sombra dos cartões e a dos destaques. */
val CardShadow = 4.dp
val HeroShadow = 8.dp

/** O painel do detalhe ao lado da lista. */
val ColorScheme.panelLayer: Color get() = surfaceContainer

/** Os cartões dentro do painel: um tom acima dele. */
val ColorScheme.panelCardLayer: Color get() = if (isDark) surfaceContainerHigh else surfaceContainerLowest

private val LocalInPanel = staticCompositionLocalOf { false }

/** Limita a [max] e centraliza numa janela mais larga. */
fun Modifier.readingWidth(max: Dp = ReadingWidth): Modifier =
    fillMaxWidth().wrapContentWidth(Alignment.CenterHorizontally).widthIn(max = max).fillMaxWidth()

/** O painel do detalhe do item ao lado da lista. */
@Composable
fun DetailPanel(content: @Composable () -> Unit) {
    CompositionLocalProvider(LocalInPanel provides true) {
        Surface(
            // A margem é de 24 dp, ou mais onde as barras do sistema ou o teclado pedem.
            Modifier.fillMaxSize().windowInsetsPadding(
                WindowInsets.safeDrawing.only(WindowInsetsSides.Top + WindowInsetsSides.End + WindowInsetsSides.Bottom)
                    .union(WindowInsets(top = Spacing.xl, right = Spacing.xl, bottom = Spacing.xl)),
            ),
            shape = MaterialTheme.shapes.extraLarge,
            color = MaterialTheme.colorScheme.panelLayer,
            shadowElevation = HeroShadow,
            content = content,
        )
    }
}

/** Um cartão sobre o fundo. [hero] é o destaque da tela, com o canto maior. */
@Composable
fun LayerCard(
    modifier: Modifier = Modifier,
    hero: Boolean = false,
    elevation: Dp = CardShadow,
    padding: PaddingValues = PaddingValues(Spacing.xl),
    spacing: Dp = Spacing.lg,
    content: @Composable ColumnScope.() -> Unit,
) {
    val scheme = MaterialTheme.colorScheme
    Surface(
        modifier.fillMaxWidth(),
        shape = if (hero) MaterialTheme.shapes.extraLarge else MaterialTheme.shapes.card,
        color = if (LocalInPanel.current) scheme.panelCardLayer else scheme.cardLayer,
        contentColor = scheme.onSurface,
        shadowElevation = elevation,
    ) {
        Column(Modifier.padding(padding), verticalArrangement = Arrangement.spacedBy(spacing), content = content)
    }
}

/** As linhas de um [LayerGroup]. */
class LayerRows internal constructor() {
    internal val rows = mutableListOf<@Composable () -> Unit>()

    fun row(content: @Composable () -> Unit) {
        rows += content
    }
}

/** Um cartão com várias linhas, separadas por um fio. */
@Composable
fun LayerGroup(modifier: Modifier = Modifier, elevation: Dp = CardShadow, inset: Dp = 0.dp, build: LayerRows.() -> Unit) {
    val rows = LayerRows().apply(build).rows
    if (rows.isEmpty()) return
    LayerCard(modifier, elevation = elevation, padding = PaddingValues()) {
        Column {
            rows.forEachIndexed { i, row ->
                if (i > 0) HorizontalDivider(Modifier.padding(start = inset), color = MaterialTheme.colorScheme.line)
                row()
            }
        }
    }
}

/**
 * Uma linha de cartão: o que vem antes, título, apoio e o que vem depois. Com a
 * fonte acima de 130%, os botões de [actions] descem para baixo do texto, que
 * senão ficaria estreito demais.
 */
@Composable
fun LayerRow(
    title: String,
    modifier: Modifier = Modifier,
    sub: String? = null,
    leading: (@Composable () -> Unit)? = null,
    trailing: (@Composable RowScope.() -> Unit)? = null,
    actions: (@Composable RowScope.() -> Unit)? = null,
    /** O recuo da esquerda: 12 com o ícone de um item, 24 sem ícone. */
    start: Dp = if (leading == null) Spacing.xl else Spacing.lg,
    titleStyle: TextStyle = MaterialTheme.typography.titleMedium,
    end: Dp = Spacing.lg,
) {
    val below = actions != null && LocalDensity.current.fontScale > 1.3f
    Row(
        modifier.fillMaxWidth().heightIn(min = 72.dp).padding(start = start, end = end, top = Spacing.sm, bottom = Spacing.sm),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        if (leading != null) Box(Modifier.padding(end = Spacing.lg)) { leading() }
        Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(Spacing.xs)) {
            Text(title, style = titleStyle)
            if (!sub.isNullOrEmpty()) {
                Text(sub, style = MaterialTheme.typography.bodyMedium, color = MaterialTheme.colorScheme.onSurfaceVariant)
            }
            if (below) Row(verticalAlignment = Alignment.CenterVertically, content = actions!!)
        }
        val end = trailing ?: actions.takeIf { !below }
        if (end != null) Row(Modifier.padding(start = Spacing.sm), verticalAlignment = Alignment.CenterVertically, content = end)
    }
}

/** Senha à mostra, código, chave ou impressão digital, na fonte mono do app. */
@Composable
fun SecretText(text: String, modifier: Modifier = Modifier, style: TextStyle = MaterialTheme.typography.bodyLarge, color: Color = Color.Unspecified) =
    Text(text, modifier, style = style, fontFamily = RobotoMono, color = color)

/** O nome de uma seção, acima do cartão dela. */
@Composable
fun SectionTitle(text: String, modifier: Modifier = Modifier) = Text(
    text,
    style = MaterialTheme.typography.titleSmall,
    color = MaterialTheme.colorScheme.onSurfaceVariant,
    modifier = modifier.padding(top = Spacing.sm).semantics { heading() },
)

/** O ícone redondo no começo de uma linha de Ajustes. */
@Composable
fun RoundIcon(@DrawableRes icon: Int) = Box(
    Modifier.size(40.dp).clip(CircleShape).background(MaterialTheme.colorScheme.secondaryContainer),
    contentAlignment = Alignment.Center,
) {
    Icon(painterResource(icon), contentDescription = null, tint = MaterialTheme.colorScheme.onSecondaryContainer, modifier = Modifier.size(20.dp))
}

/** O cadeado do alto das abas. */
@Composable
fun LockButton(onLock: () -> Unit) {
    val scheme = MaterialTheme.colorScheme
    FilledTonalIconButton(
        onClick = onLock,
        modifier = Modifier.size(48.dp),
        colors = IconButtonDefaults.filledTonalIconButtonColors(containerColor = scheme.tertiaryContainer, contentColor = scheme.onTertiaryContainer),
    ) {
        Icon(painterResource(R.drawable.ic_lock), contentDescription = stringResource(R.string.action_lock))
    }
}

/**
 * Escolha de uma entre poucas opções, em peças lado a lado: a escolhida é
 * redonda, e as outras só por fora. Com fonte grande, uma embaixo da outra.
 */
@Composable
fun <T> Segments(options: List<Pair<T, String>>, chosen: T, onPick: (T) -> Unit, container: Color = MaterialTheme.colorScheme.cardLayer) {
    val scheme = MaterialTheme.colorScheme
    val stacked = LocalDensity.current.fontScale > 1.3f
    val piece: @Composable (Int, T, String, Modifier) -> Unit = { i, value, label, modifier ->
        val on = value == chosen
        val round = CornerSize(24.dp)
        val small = CornerSize(8.dp)
        val first = if (on || stacked || i == 0) round else small
        val last = if (on || stacked || i == options.lastIndex) round else small
        Box(
            modifier.heightIn(min = 48.dp)
                .clip(RoundedCornerShape(first, last, last, first))
                .background(if (on) scheme.secondaryContainer else container)
                .selectable(on, role = Role.RadioButton) { onPick(value) }
                .padding(Spacing.sm),
            contentAlignment = Alignment.Center,
        ) {
            Text(label, style = MaterialTheme.typography.labelLarge, color = if (on) scheme.onSecondaryContainer else scheme.onSurfaceVariant, textAlign = TextAlign.Center)
        }
    }
    if (stacked) {
        Column(Modifier.selectableGroup(), verticalArrangement = Arrangement.spacedBy(Spacing.xs)) {
            options.forEachIndexed { i, (value, label) -> piece(i, value, label, Modifier.fillMaxWidth()) }
        }
    } else {
        Row(Modifier.selectableGroup(), horizontalArrangement = Arrangement.spacedBy(Spacing.xs)) {
            options.forEachIndexed { i, (value, label) -> piece(i, value, label, Modifier.weight(1f)) }
        }
    }
}

/** A força de uma senha, de 0 a 4: a barra e o nome ao lado. */
@Composable
fun StrengthBar(strength: Int) {
    val names = listOf(R.string.strength_0, R.string.strength_1, R.string.strength_2, R.string.strength_3, R.string.strength_4)
    val color = when {
        strength <= 1 -> MaterialTheme.colorScheme.error
        strength == 2 -> MaterialTheme.extraColors.warn
        else -> MaterialTheme.colorScheme.primary
    }
    Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(Spacing.sm)) {
        LinearProgressIndicator(
            progress = { (strength + 1) / 5f },
            modifier = Modifier.weight(1f).clearAndSetSemantics {},
            color = color,
            trackColor = MaterialTheme.colorScheme.surfaceContainerHighest,
            gapSize = 0.dp,
            drawStopIndicator = {},
        )
        Text(
            stringResource(R.string.strength_label, stringResource(names[strength.coerceIn(0, 4)])),
            style = MaterialTheme.typography.bodySmall,
            color = MaterialTheme.colorScheme.onSurfaceVariant,
        )
    }
}
