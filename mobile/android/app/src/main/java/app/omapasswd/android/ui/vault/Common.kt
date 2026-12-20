package app.omapasswd.android.ui.vault

import androidx.annotation.DrawableRes
import androidx.annotation.StringRes
import androidx.compose.material3.SnackbarDuration
import androidx.compose.material3.SnackbarHostState
import androidx.compose.material3.SnackbarResult
import androidx.compose.runtime.Composable
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.staticCompositionLocalOf
import androidx.compose.ui.graphics.Color
import androidx.compose.material3.MaterialTheme
import androidx.compose.ui.platform.LocalContext
import app.omapasswd.android.AppContainer
import app.omapasswd.android.R
import app.omapasswd.android.ui.theme.LocalExtraColors
import app.omapasswd.ffi.ItemKind
import java.time.Clock
import java.time.Instant
import java.time.ZoneId
import java.time.format.DateTimeFormatter
import java.time.format.FormatStyle
import kotlinx.coroutines.launch

/** Os avisos curtos do app destravado (cópia, Desfazer). */
val LocalSnackbar = staticCompositionLocalOf { SnackbarHostState() }

/**
 * Copia com a cópia segura (D7) e avisa o que foi copiado e quando a área de
 * transferência será limpa.
 */
@Composable
fun rememberCopy(container: AppContainer): (what: String, text: String) -> Unit {
    val snack = LocalSnackbar.current
    val scope = rememberCoroutineScope()
    val res = LocalContext.current.resources
    return { what, text ->
        val secs = container.clipboard.copy(what, text)
        scope.launch {
            snack.currentSnackbarData?.dismiss()
            snack.tell(res.getString(R.string.copied, what, secs.toInt()))
        }
    }
}

/** Mostra "Desfazer" e chama [undo] se o usuário tocar nele. */
/** Um aviso curto que toma o lugar do que estiver na tela, em vez de esperar na fila. */
suspend fun SnackbarHostState.tell(message: String, duration: SnackbarDuration = SnackbarDuration.Short) {
    currentSnackbarData?.dismiss()
    showSnackbar(message, duration = duration)
}

suspend fun SnackbarHostState.offerUndo(message: String, action: String, undo: suspend () -> Unit) {
    currentSnackbarData?.dismiss()
    if (showSnackbar(message, action, withDismissAction = false, duration = SnackbarDuration.Long) == SnackbarResult.ActionPerformed) undo()
}

@DrawableRes
fun kindIcon(kind: ItemKind): Int = when (kind) {
    ItemKind.LOGIN -> R.drawable.ic_key
    ItemKind.SECURE_NOTE -> R.drawable.ic_description
    ItemKind.CARD -> R.drawable.ic_credit_card
    ItemKind.IDENTITY -> R.drawable.ic_badge
    ItemKind.DOCUMENT -> R.drawable.ic_attach_file
    ItemKind.SSH_KEY -> R.drawable.ic_terminal
    ItemKind.WIFI_NETWORK -> R.drawable.ic_wifi
    ItemKind.PASSKEY -> R.drawable.ic_passkey
}

@StringRes
fun kindLabel(kind: ItemKind): Int = when (kind) {
    ItemKind.LOGIN -> R.string.kind_login
    ItemKind.SECURE_NOTE -> R.string.kind_note
    ItemKind.CARD -> R.string.kind_card
    ItemKind.IDENTITY -> R.string.kind_identity
    ItemKind.DOCUMENT -> R.string.kind_document
    ItemKind.SSH_KEY -> R.string.kind_ssh
    ItemKind.WIFI_NETWORK -> R.string.kind_wifi
    ItemKind.PASSKEY -> R.string.kind_passkey
}

/** Fundo e cor do avatar de cada tipo, como no mockup. */
@Composable
fun kindColors(kind: ItemKind): Pair<Color, Color> {
    val c = MaterialTheme.colorScheme
    val x = LocalExtraColors.current
    return when (kind) {
        ItemKind.LOGIN -> c.secondaryContainer to c.onSecondaryContainer
        ItemKind.CARD, ItemKind.WIFI_NETWORK -> c.tertiaryContainer to c.onTertiaryContainer
        ItemKind.SECURE_NOTE -> x.warnContainer to x.onWarnContainer
        ItemKind.IDENTITY, ItemKind.DOCUMENT -> x.idContainer to x.onIdContainer
        ItemKind.SSH_KEY -> c.surfaceContainerHighest to c.onSurface
        ItemKind.PASSKEY -> c.primaryContainer to c.onPrimaryContainer
    }
}

/** O nome do campo principal copiado pela lista. */
@StringRes
fun mainFieldLabel(field: String): Int = when (field) {
    "number" -> R.string.field_number
    "public_key" -> R.string.field_public_key
    else -> R.string.field_password
}

fun timeOf(ms: Long, clock: Clock): String =
    DateTimeFormatter.ofPattern("HH:mm").withZone(clock.zone.takeIf { it != null } ?: ZoneId.systemDefault()).format(Instant.ofEpochMilli(ms))

fun dateOf(ms: Long, clock: Clock): String =
    DateTimeFormatter.ofLocalizedDate(FormatStyle.MEDIUM).withZone(clock.zone).format(Instant.ofEpochMilli(ms))

/** A hora, se foi hoje; a data, se não. */
fun whenOf(ms: Long, clock: Clock): String {
    val zone = clock.zone
    val day = Instant.ofEpochMilli(ms).atZone(zone).toLocalDate()
    return if (day == java.time.LocalDate.now(clock)) timeOf(ms, clock) else dateOf(ms, clock)
}
