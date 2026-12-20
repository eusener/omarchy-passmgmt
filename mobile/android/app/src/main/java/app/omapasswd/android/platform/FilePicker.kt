package app.omapasswd.android.platform

import android.content.ActivityNotFoundException
import android.content.Intent
import android.net.Uri
import android.os.ParcelFileDescriptor
import android.provider.OpenableColumns
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.runtime.Composable
import androidx.compose.runtime.remember
import androidx.compose.runtime.staticCompositionLocalOf
import androidx.compose.ui.platform.LocalContext
import androidx.core.content.FileProvider
import app.omapasswd.android.data.PickedFile
import java.io.File

/**
 * O seletor de arquivos, o "Salvar como" e "abrir com" do Android. Cada um
 * sai do app por um momento, então avisa o bloqueio antes ([onLeave], D5).
 */
interface FilePicker {
    fun pick(onPicked: (PickedFile) -> Unit)
    fun create(name: String, mime: String, onTarget: (ParcelFileDescriptor) -> Unit)

    /** `false` se nenhum app abre o arquivo. */
    fun openWith(file: File, mime: String): Boolean
}

/** Os testes trocam o seletor. */
val LocalFilePicker = staticCompositionLocalOf<FilePicker?> { null }

@Composable
fun rememberFilePicker(onLeave: () -> Unit): FilePicker {
    LocalFilePicker.current?.let { return it }
    val context = LocalContext.current
    val state = remember { PickerState() }
    val open = rememberLauncherForActivityResult(ActivityResultContracts.OpenDocument()) { uri ->
        val cb = state.onPicked.also { state.onPicked = null }
        if (uri != null && cb != null) cb(picked(context.contentResolver, uri))
    }
    val create = rememberLauncherForActivityResult(ActivityResultContracts.CreateDocument("*/*")) { uri ->
        val cb = state.onTarget.also { state.onTarget = null }
        if (uri != null && cb != null) context.contentResolver.openFileDescriptor(uri, "wt")?.let(cb)
    }
    return remember {
        object : FilePicker {
            override fun pick(onPicked: (PickedFile) -> Unit) {
                state.onPicked = onPicked
                onLeave()
                open.launch(arrayOf("*/*"))
            }

            override fun create(name: String, mime: String, onTarget: (ParcelFileDescriptor) -> Unit) {
                state.onTarget = onTarget
                onLeave()
                create.launch(name)
            }

            override fun openWith(file: File, mime: String): Boolean {
                val uri = FileProvider.getUriForFile(context, context.packageName + ".open", file)
                val intent = Intent(Intent.ACTION_VIEW).setDataAndType(uri, mime).addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
                return try {
                    onLeave()
                    context.startActivity(Intent.createChooser(intent, null).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK))
                    true
                } catch (_: ActivityNotFoundException) {
                    false
                }
            }
        }
    }
}

private class PickerState {
    var onPicked: ((PickedFile) -> Unit)? = null
    var onTarget: ((ParcelFileDescriptor) -> Unit)? = null
}

private fun picked(resolver: android.content.ContentResolver, uri: Uri): PickedFile {
    var name = "anexo"
    var size = -1L
    resolver.query(uri, arrayOf(OpenableColumns.DISPLAY_NAME, OpenableColumns.SIZE), null, null, null)?.use { c ->
        if (c.moveToFirst()) {
            c.getString(0)?.let { name = it }
            if (!c.isNull(1)) size = c.getLong(1)
        }
    }
    val open = { resolver.openFileDescriptor(uri, "r") ?: throw IllegalStateException("arquivo sumiu") }
    if (size < 0) size = open().use { it.statSize }
    return PickedFile(name, size, open)
}
