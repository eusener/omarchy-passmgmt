package app.omapasswd.android.ui.vault

import androidx.annotation.StringRes
import androidx.compose.material3.SnackbarDuration
import androidx.compose.material3.SnackbarHostState
import androidx.compose.material3.SnackbarResult
import androidx.compose.runtime.Composable
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.staticCompositionLocalOf
import androidx.compose.ui.platform.LocalContext
import app.omapasswd.android.AppContainer
import app.omapasswd.android.R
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
