package app.omapasswd.android.ui.qr

import android.Manifest
import android.content.pm.PackageManager
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.runtime.Composable
import androidx.compose.runtime.Stable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.platform.LocalContext
import androidx.core.content.ContextCompat

/** A permissão da câmera, pedida na hora do uso (D8). */
@Stable
interface CameraPermission {
    val granted: Boolean

    /** O usuário recusou o último pedido. */
    val denied: Boolean

    fun request()
}

@Composable
fun rememberCameraPermission(): CameraPermission {
    val context = LocalContext.current
    val state = remember {
        object : CameraPermission {
            var grantedState by mutableStateOf(
                ContextCompat.checkSelfPermission(context, Manifest.permission.CAMERA) == PackageManager.PERMISSION_GRANTED,
            )
            var deniedState by mutableStateOf(false)
            var launch: () -> Unit = {}
            override val granted get() = grantedState
            override val denied get() = deniedState
            override fun request() = launch()
        }
    }
    val launcher = rememberLauncherForActivityResult(ActivityResultContracts.RequestPermission()) { ok ->
        state.grantedState = ok
        state.deniedState = !ok
    }
    state.launch = { launcher.launch(Manifest.permission.CAMERA) }
    return state
}
