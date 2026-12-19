package app.omapasswd.android.ui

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
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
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
    iconTint: androidx.compose.ui.graphics.Color = MaterialTheme.colorScheme.primary,
) {
    Surface(Modifier.fillMaxSize()) {
        Column(
            Modifier
                .safeDrawingPadding()
                .verticalScroll(rememberScrollState())
                .padding(horizontal = 24.dp, vertical = 48.dp),
            verticalArrangement = Arrangement.spacedBy(16.dp),
        ) {
            Icon(painterResource(icon), contentDescription = null, tint = iconTint, modifier = Modifier.size(48.dp))
            Text(title, style = MaterialTheme.typography.headlineMedium, modifier = Modifier.semantics { heading() })
            Text(body, style = MaterialTheme.typography.bodyLarge, color = MaterialTheme.colorScheme.onSurfaceVariant)
            if (action != null) {
                Button(onClick = onAction, modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp).padding(top = 16.dp)) {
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

/** Lugar da entrada e do destravar, que chegam no grupo 5. */
@Composable
fun PendingScreen(title: String) {
    Surface(Modifier.fillMaxSize()) {
        Column(Modifier.safeDrawingPadding().padding(24.dp), horizontalAlignment = Alignment.Start) {
            Text(title, style = MaterialTheme.typography.headlineMedium, modifier = Modifier.semantics { heading() })
        }
    }
}
