package app.omapasswd.android.ui.components

import kotlin.math.sin
import kotlin.math.cos
import androidx.compose.foundation.shape.GenericShape
import app.omapasswd.android.ui.theme.card
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.AnnotatedString
import androidx.compose.ui.semantics.text
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.draw.clip
import androidx.compose.ui.Alignment
import androidx.compose.material3.TextButton
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.ExperimentalMaterial3ExpressiveApi
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.DropdownMenu
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.clickable
import androidx.compose.foundation.background
import androidx.compose.foundation.BorderStroke
import androidx.annotation.DrawableRes
import app.omapasswd.android.ui.theme.secret
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.graphics.Shape
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.draw.shadow
import androidx.compose.runtime.staticCompositionLocalOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.material3.TextFieldDefaults
import androidx.compose.material3.TextField
import androidx.compose.material3.LocalTextStyle
import androidx.compose.material3.ButtonDefaults
import androidx.compose.foundation.interaction.collectIsFocusedAsState
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawingPadding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Button
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.LocalContentColor
import androidx.compose.foundation.layout.size
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.contentType
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.autofill.ContentType
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.text.input.PasswordVisualTransformation
import androidx.compose.ui.text.input.VisualTransformation
import androidx.compose.ui.unit.dp
import app.omapasswd.android.R

private val LocalGlow = staticCompositionLocalOf { false }

/** Uma tela com título próprio: voltar, título, texto e o conteúdo, com rolagem. */
@Composable
fun StepScreen(title: String, onBack: (() -> Unit)?, body: String? = null, content: @Composable ColumnScope.() -> Unit) =
    Page(onBack, ReadingWidth, 16.dp) {
        Column(verticalArrangement = Arrangement.spacedBy(4.dp)) {
            Text(title, style = MaterialTheme.typography.headlineLarge, modifier = Modifier.semantics { heading() })
            if (body != null) Text(body, style = MaterialTheme.typography.bodyMedium, color = MaterialTheme.colorScheme.onSurfaceVariant)
        }
        content()
    }

/** Um passo da entrada: mais estreito, e o botão principal brilha (D4). */
@Composable
fun EntryStep(title: String, onBack: (() -> Unit)?, body: String? = null, content: @Composable ColumnScope.() -> Unit) = EntryPage(onBack) {
    Text(title, style = MaterialTheme.typography.headlineLarge, modifier = Modifier.semantics { heading() })
    if (body != null) Text(body, style = MaterialTheme.typography.bodyLarge, color = MaterialTheme.colorScheme.onSurfaceVariant)
    content()
}

/** A página da entrada e do cofre travado, sem título pronto. */
@Composable
fun EntryPage(onBack: (() -> Unit)? = null, content: @Composable ColumnScope.() -> Unit) =
    CompositionLocalProvider(LocalGlow provides true) { Page(onBack, EntryWidth, 24.dp, content) }

/**
 * A página de rolagem dos passos. A coluna tem pelo menos a altura da tela:
 * um `Spacer` com peso empurra o que vem depois dele para baixo.
 */
@Composable
private fun Page(onBack: (() -> Unit)?, maxWidth: Dp, side: Dp, content: @Composable ColumnScope.() -> Unit) {
    BoxWithConstraints(Modifier.fillMaxSize().safeDrawingPadding().imePadding()) {
        val height = maxHeight
        Column(
            Modifier.fillMaxSize().verticalScroll(rememberScrollState()).heightIn(min = height).padding(horizontal = side).padding(top = 8.dp, bottom = 32.dp)
                .readingWidth(maxWidth),
            verticalArrangement = Arrangement.spacedBy(16.dp),
        ) {
            if (onBack != null) {
                // O alvo de 48 dp começa a 4 dp da borda, e a seta alinha com o título.
                IconButton(onClick = onBack, modifier = Modifier.offset(x = 4.dp - side)) {
                    Icon(painterResource(R.drawable.ic_arrow_back), contentDescription = stringResource(R.string.action_back))
                }
            }
            content()
        }
    }
}

/** O contorno do selo nos mockups: nove pontas, com o raio indo de 5/6 a 1. */
private val Seal = GenericShape { size, _ ->
    for (i in 0 until 360 step 3) {
        val a = Math.toRadians(i.toDouble())
        val r = (11 + cos(9 * a)) / 12
        val x = (size.width / 2 * (1 + r * sin(a))).toFloat()
        val y = (size.height / 2 * (1 - r * cos(a))).toFloat()
        if (i == 0) moveTo(x, y) else lineTo(x, y)
    }
    close()
}

/** O selo com o cadeado, na chegada e no cofre travado. */
@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
fun SealBadge(modifier: Modifier = Modifier, content: @Composable () -> Unit) = Box(
    modifier.size(96.dp).clip(Seal).background(MaterialTheme.colorScheme.primaryContainer),
    contentAlignment = Alignment.Center,
) {
    CompositionLocalProvider(LocalContentColor provides MaterialTheme.colorScheme.onPrimaryContainer, content = content)
}

/** O botão principal de um passo; mostra o progresso enquanto espera. */
@Composable
fun PrimaryButton(text: String, onClick: () -> Unit, busy: Boolean = false, enabled: Boolean = true, @DrawableRes icon: Int? = null) {
    val active = enabled && !busy
    val primary = MaterialTheme.colorScheme.primary
    val glow = if (LocalGlow.current && active) {
        Modifier.shadow(12.dp, ButtonDefaults.shape, clip = false, ambientColor = primary, spotColor = primary)
    } else {
        Modifier
    }
    Button(onClick = onClick, enabled = active, modifier = Modifier.fillMaxWidth().heightIn(min = 56.dp).then(glow)) {
        // Do tamanho do texto e na cor dele: cabe no botão e aparece em qualquer tema.
        if (busy) CircularProgressIndicator(Modifier.padding(end = 8.dp).size(16.dp), color = LocalContentColor.current, strokeWidth = 2.dp)
        ButtonContent(text, icon)
    }
}

/** A segunda opção, em contorno. */
@Composable
fun SecondaryButton(text: String, onClick: () -> Unit, enabled: Boolean = true, @DrawableRes icon: Int? = null) = OutlinedButton(
    onClick = onClick,
    enabled = enabled,
    modifier = Modifier.fillMaxWidth().heightIn(min = 56.dp),
    colors = ButtonDefaults.outlinedButtonColors(contentColor = MaterialTheme.colorScheme.onSurfaceVariant),
    border = BorderStroke(1.dp, MaterialTheme.colorScheme.outlineVariant),
) { ButtonContent(text, icon) }

/** A opção mais discreta, só texto. */
@Composable
fun PlainButton(text: String, onClick: () -> Unit, @DrawableRes icon: Int? = null) =
    TextButton(onClick = onClick, modifier = Modifier.fillMaxWidth().heightIn(min = 56.dp)) { ButtonContent(text, icon) }

@Composable
private fun ButtonContent(text: String, @DrawableRes icon: Int?) {
    if (icon != null) Icon(painterResource(icon), contentDescription = null, modifier = Modifier.padding(end = 8.dp).size(24.dp))
    Text(text, style = MaterialTheme.typography.bodyLarge, fontWeight = FontWeight.Medium, textAlign = TextAlign.Center)
}

/** Um botão pequeno em contorno, dentro de um cartão ou de uma linha. */
@Composable
fun SmallButton(text: String, onClick: () -> Unit, modifier: Modifier = Modifier, enabled: Boolean = true) = OutlinedButton(
    onClick = onClick,
    modifier = modifier,
    enabled = enabled,
    colors = ButtonDefaults.outlinedButtonColors(contentColor = MaterialTheme.colorScheme.onSurfaceVariant),
    border = BorderStroke(1.dp, MaterialTheme.colorScheme.outlineVariant),
    contentPadding = PaddingValues(horizontal = 16.dp),
) { Text(text) }

/** Uma mensagem de erro lida pelo leitor de tela assim que aparece. */
@Composable
fun ErrorText(text: String?) {
    if (text == null) return
    Text(
        text,
        color = MaterialTheme.colorScheme.error,
        style = MaterialTheme.typography.bodyMedium,
        modifier = Modifier.semantics { liveRegion = LiveRegionMode.Assertive },
    )
}

/**
 * O campo de texto do app: preenchido, sem linha embaixo, com o rótulo em cima.
 * O foco é uma borda na cor principal, e o erro, uma na cor de erro.
 */
@Composable
fun FilledField(
    value: String,
    onValueChange: (String) -> Unit,
    modifier: Modifier = Modifier,
    label: String? = null,
    placeholder: String? = null,
    container: Color = MaterialTheme.colorScheme.surfaceContainerHighest,
    shape: Shape = MaterialTheme.shapes.card,
    elevation: Dp = 0.dp,
    textStyle: TextStyle = LocalTextStyle.current,
    singleLine: Boolean = false,
    minLines: Int = 1,
    isError: Boolean = false,
    visualTransformation: VisualTransformation = VisualTransformation.None,
    keyboardOptions: KeyboardOptions = KeyboardOptions.Default,
    keyboardActions: KeyboardActions = KeyboardActions.Default,
    leadingIcon: (@Composable () -> Unit)? = null,
    trailingIcon: (@Composable () -> Unit)? = null,
    /** Vai no campo em si, e não no conjunto com o rótulo. */
    field: Modifier = Modifier,
) {
    val interaction = remember { MutableInteractionSource() }
    val focused by interaction.collectIsFocusedAsState()
    val border = when {
        isError -> MaterialTheme.colorScheme.error
        focused -> MaterialTheme.colorScheme.primary
        else -> Color.Transparent
    }
    Labeled(label, modifier) {
        TextField(
            value = value,
            onValueChange = onValueChange,
            // O rótulo de fora é lido como parte do campo.
            modifier = Modifier.fillMaxWidth().then(if (elevation > 0.dp) Modifier.shadow(elevation, shape) else Modifier).border(2.dp, border, shape)
                .then(if (label != null) Modifier.semantics { text = AnnotatedString(label) } else Modifier).then(field),
            placeholder = placeholder?.let { { Text(it) } },
            leadingIcon = leadingIcon,
            trailingIcon = trailingIcon,
            textStyle = textStyle,
            singleLine = singleLine,
            minLines = minLines,
            isError = isError,
            visualTransformation = visualTransformation,
            keyboardOptions = keyboardOptions,
            keyboardActions = keyboardActions,
            interactionSource = interaction,
            shape = shape,
            colors = TextFieldDefaults.colors(
                focusedContainerColor = container,
                unfocusedContainerColor = container,
                errorContainerColor = container,
                focusedIndicatorColor = Color.Transparent,
                unfocusedIndicatorColor = Color.Transparent,
                errorIndicatorColor = Color.Transparent,
            ),
        )
    }
}

/** O rótulo de um campo, acima dele. O leitor de tela o lê com o campo. */
@Composable
private fun Labeled(label: String?, modifier: Modifier = Modifier, field: @Composable () -> Unit) {
    Column(modifier.fillMaxWidth(), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        if (label != null) {
            Text(
                label,
                style = MaterialTheme.typography.labelMedium,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
                modifier = Modifier.clearAndSetSemantics {},
            )
        }
        field()
    }
}

/** Um campo que abre uma lista de opções. */
@Composable
fun <T> SelectField(label: String, options: List<Pair<T, String>>, chosen: T, onPick: (T) -> Unit) {
    var open by remember { mutableStateOf(false) }
    val current = options.firstOrNull { it.first == chosen }?.second.orEmpty()
    Labeled(label) {
        Box {
            Row(
                Modifier.fillMaxWidth().heightIn(min = 56.dp).clip(MaterialTheme.shapes.card).background(MaterialTheme.colorScheme.surfaceContainerHighest)
                    .clickable(role = Role.DropdownList) { open = true }
                    .semantics { contentDescription = label }
                    .padding(horizontal = 16.dp, vertical = 12.dp),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Text(current, style = MaterialTheme.typography.bodyLarge, modifier = Modifier.weight(1f))
                Icon(painterResource(R.drawable.ic_arrow_drop_down), contentDescription = null)
            }
            DropdownMenu(expanded = open, onDismissRequest = { open = false }, shape = MaterialTheme.shapes.large) {
                options.forEach { (value, name) ->
                    DropdownMenuItem(text = { Text(name) }, onClick = {
                        open = false
                        onPick(value)
                    })
                }
            }
        }
    }
}

@Composable
fun TextInput(
    value: String,
    onValueChange: (String) -> Unit,
    label: String,
    modifier: Modifier = Modifier,
    keyboardType: KeyboardType = KeyboardType.Text,
    contentType: ContentType? = null,
    /** Chaves e códigos, na fonte dos segredos. */
    secret: Boolean = false,
) {
    FilledField(
        value = value,
        onValueChange = onValueChange,
        label = label,
        textStyle = LocalTextStyle.current.let { if (secret) it.secret else it },
        singleLine = true,
        keyboardOptions = KeyboardOptions(keyboardType = keyboardType, imeAction = ImeAction.Next, autoCorrectEnabled = false),
        modifier = modifier,
        field = if (contentType != null) Modifier.semantics { this.contentType = contentType } else Modifier,
    )
}

/** Campo de senha com o botão de mostrar; nunca sugere nem guarda no teclado. */
@Composable
fun PasswordInput(
    value: String,
    onValueChange: (String) -> Unit,
    label: String,
    modifier: Modifier = Modifier,
    onDone: (() -> Unit)? = null,
    isError: Boolean = false,
    placeholder: String? = null,
    /** Outro botão do campo, depois do de mostrar. */
    action: (@Composable () -> Unit)? = null,
) {
    var visible by rememberSaveable { mutableStateOf(false) }
    FilledField(
        value = value,
        onValueChange = onValueChange,
        label = label,
        placeholder = placeholder,
        textStyle = LocalTextStyle.current.let { if (visible) it.secret else it },
        singleLine = true,
        isError = isError,
        visualTransformation = if (visible) VisualTransformation.None else PasswordVisualTransformation(),
        keyboardOptions = KeyboardOptions(
            keyboardType = KeyboardType.Password,
            imeAction = if (onDone != null) ImeAction.Done else ImeAction.Next,
            autoCorrectEnabled = false,
        ),
        keyboardActions = KeyboardActions(onDone = { onDone?.invoke() }),
        trailingIcon = {
            Row {
                IconButton(onClick = { visible = !visible }) {
                    Icon(
                        painterResource(if (visible) R.drawable.ic_visibility_off else R.drawable.ic_visibility),
                        contentDescription = stringResource(if (visible) R.string.password_hide else R.string.password_show),
                    )
                }
                action?.invoke()
            }
        },
        modifier = modifier,
    )
}
