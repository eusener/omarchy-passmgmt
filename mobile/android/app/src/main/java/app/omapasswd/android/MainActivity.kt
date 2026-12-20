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

    /** Com a janela em foco o Android deixa ler a área de transferência (D7). */
    override fun onWindowFocusChanged(hasFocus: Boolean) {
        super.onWindowFocusChanged(hasFocus)
        if (hasFocus) (application as OmapasswdApp).clipboard.onForeground()
    }
}
