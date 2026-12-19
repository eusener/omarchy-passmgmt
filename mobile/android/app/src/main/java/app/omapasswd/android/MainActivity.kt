package app.omapasswd.android

import android.os.Bundle
import androidx.activity.ComponentActivity
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import app.omapasswd.android.ui.AppRoot
import app.omapasswd.android.ui.theme.OmapasswdTheme

class MainActivity : ComponentActivity() {
    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        enableEdgeToEdge()
        val container = (application as OmapasswdApp).container
        setContent {
            OmapasswdTheme {
                AppRoot(container)
            }
        }
    }
}
