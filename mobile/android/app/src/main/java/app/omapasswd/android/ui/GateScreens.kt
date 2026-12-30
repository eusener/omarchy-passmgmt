package app.omapasswd.android.ui

import app.omapasswd.android.ui.components.EntryWidth
import app.omapasswd.android.ui.components.readingWidth
import androidx.annotation.DrawableRes
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawingPadding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Button
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import app.omapasswd.android.R

/** Uma tela de aviso que ocupa tudo: ícone, título, texto e uma ação. */
@Composable
fun NoticeScreen(
    @DrawableRes icon: Int,
    title: String,
    body: String,
    action: String?,
    onAction: () -> Unit,
    iconTint: Color = MaterialTheme.colorScheme.primary,
) {
    // Transparente: o fundo do AppRoot aparece por trás.
    Surface(Modifier.fillMaxSize(), color = Color.Transparent, contentColor = MaterialTheme.colorScheme.onBackground) {
        Column(
            Modifier
                .safeDrawingPadding()
                .verticalScroll(rememberScrollState())
                .padding(horizontal = 24.dp, vertical = 48.dp)
                .readingWidth(EntryWidth),
            verticalArrangement = Arrangement.spacedBy(16.dp),
        ) {
            Icon(painterResource(icon), contentDescription = null, tint = iconTint, modifier = Modifier.size(48.dp))
            Text(title, style = MaterialTheme.typography.headlineLarge, modifier = Modifier.semantics { heading() })
            Text(body, style = MaterialTheme.typography.bodyLarge, color = MaterialTheme.colorScheme.onSurfaceVariant)
            if (action != null) {
                Button(onClick = onAction, modifier = Modifier.fillMaxWidth().padding(top = 16.dp).heightIn(min = 56.dp)) {
                    Text(action)
                }
            }
        }
    }
}

@Composable
fun NoScreenLockScreen(onOpenSettings: () -> Unit) = NoticeScreen(
    icon = R.drawable.ic_phonelink_lock,
    title = stringResource(R.string.no_lock_title),
    body = stringResource(R.string.no_lock_body),
    action = stringResource(R.string.no_lock_open_settings),
    onAction = onOpenSettings,
)

@Composable
fun ScreenLockRemovedScreen(onEnterAgain: () -> Unit) = NoticeScreen(
    icon = R.drawable.ic_lock_reset,
    title = stringResource(R.string.lock_removed_title),
    body = stringResource(R.string.lock_removed_body),
    action = stringResource(R.string.lock_removed_enter),
    onAction = onEnterAgain,
    iconTint = MaterialTheme.colorScheme.error,
)
