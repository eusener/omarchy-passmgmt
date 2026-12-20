package app.omapasswd.android.ui.qr

import android.content.Intent
import android.net.Uri
import android.provider.Settings
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Button
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.runtime.staticCompositionLocalOf
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import app.omapasswd.android.R

/** Câmera e permissão trocadas nos testes. */
class QrOverrides(val permission: CameraPermission, val camera: @Composable (onText: (String) -> Unit) -> Unit)

val LocalQrOverrides = staticCompositionLocalOf<QrOverrides?> { null }

/**
 * Lê um QR dos tipos esperados (D8). A câmera só abre com a permissão; se
 * ela for negada, a alternativa digitada continua disponível.
 *
 * @param camera a câmera de verdade por padrão; os testes passam uma falsa.
 */
@Composable
fun QrScanner(
    expected: Set<QrKind>,
    hint: String,
    onResult: (String) -> Unit,
    modifier: Modifier = Modifier,
    /** A mensagem para um QR de outro tipo; a câmera continua procurando. */
    wrongKindText: String? = null,
    /** Aceita também um texto digitado que não tem o prefixo (a chave 2FA em base32). */
    acceptTyped: ((String) -> Boolean)? = null,
    permission: CameraPermission = LocalQrOverrides.current?.permission ?: rememberCameraPermission(),
    camera: @Composable (onText: (String) -> Unit) -> Unit = LocalQrOverrides.current?.camera ?: { CameraPreview(it, Modifier) },
) {
    var wrongKind by remember { mutableStateOf(false) }
    var typing by remember { mutableStateOf(false) }
    var done by remember { mutableStateOf(false) }
    val accept: (String, Boolean) -> Unit = { text, typed ->
        if (!done) {
            if (QrKind.of(text) in expected || (typed && acceptTyped?.invoke(text.trim()) == true)) {
                done = true
                onResult(text.trim())
            } else {
                wrongKind = true
            }
        }
    }
    LaunchedEffect(permission.granted) {
        if (!permission.granted && !permission.denied) permission.request()
    }
    Column(modifier, verticalArrangement = Arrangement.spacedBy(16.dp)) {
        Text(hint, style = MaterialTheme.typography.bodyLarge, color = MaterialTheme.colorScheme.onSurfaceVariant)
        Box(
            Modifier.fillMaxWidth().height(340.dp).clip(RoundedCornerShape(28.dp)).background(Color(0xFF191C1C)),
            contentAlignment = Alignment.Center,
        ) {
            when {
                permission.granted -> {
                    camera { accept(it, false) }
                    Box(Modifier.size(220.dp).border(3.dp, Color(0xFF82D5CB), RoundedCornerShape(32.dp)))
                    Text(
                        if (wrongKind) wrongKindText ?: stringResource(R.string.qr_wrong_kind) else stringResource(R.string.qr_searching),
                        color = Color(0xFFECF2EF),
                        style = MaterialTheme.typography.bodyMedium,
                        modifier = Modifier.align(Alignment.BottomCenter).padding(16.dp).semantics { liveRegion = LiveRegionMode.Polite },
                    )
                }
                permission.denied -> CameraDenied()
                else -> Unit
            }
        }
        if (typing) {
            TypedCode(
                onDismiss = { typing = false },
                onDone = {
                    typing = false
                    wrongKind = false
                    accept(it, true)
                },
            )
        } else {
            OutlinedButton(onClick = { typing = true }, modifier = Modifier.fillMaxWidth().heightIn(min = 56.dp)) {
                Icon(painterResource(R.drawable.ic_keyboard), contentDescription = null)
                Text(stringResource(R.string.qr_type_instead), modifier = Modifier.padding(start = 8.dp))
            }
        }
        if (wrongKind && !permission.granted) {
            Text(wrongKindText ?: stringResource(R.string.qr_wrong_kind), color = MaterialTheme.colorScheme.error, style = MaterialTheme.typography.bodyMedium)
        }
    }
}

@Composable
private fun CameraDenied() {
    val context = LocalContext.current
    Column(Modifier.padding(24.dp), horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.spacedBy(12.dp)) {
        Icon(painterResource(R.drawable.ic_no_photography), contentDescription = null, tint = Color(0xFFECF2EF), modifier = Modifier.size(40.dp))
        Text(stringResource(R.string.qr_camera_denied), color = Color(0xFFECF2EF), style = MaterialTheme.typography.bodyMedium)
        Button(onClick = {
            context.startActivity(
                Intent(Settings.ACTION_APPLICATION_DETAILS_SETTINGS, Uri.fromParts("package", context.packageName, null))
                    .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK),
            )
        }) { Text(stringResource(R.string.qr_open_app_settings)) }
    }
}

/** A alternativa à câmera: colar ou digitar o texto do QR. */
@Composable
private fun TypedCode(onDismiss: () -> Unit, onDone: (String) -> Unit) {
    var text by remember { mutableStateOf("") }
    Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
        OutlinedTextField(
            value = text,
            onValueChange = { text = it },
            label = { Text(stringResource(R.string.qr_type_label)) },
            minLines = 3,
            modifier = Modifier.fillMaxWidth(),
        )
        Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.End) {
            TextButton(onClick = onDismiss) { Text(stringResource(R.string.action_cancel)) }
            TextButton(onClick = { onDone(text) }, enabled = text.isNotBlank()) { Text(stringResource(R.string.action_continue)) }
        }
    }
}
