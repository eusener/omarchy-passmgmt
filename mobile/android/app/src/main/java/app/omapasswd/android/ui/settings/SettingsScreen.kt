package app.omapasswd.android.ui.settings

import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawingPadding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.selection.selectableGroup
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.ListItem
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.RadioButton
import androidx.compose.material3.Text
import androidx.compose.foundation.clickable
import androidx.compose.material3.Icon
import androidx.compose.ui.res.painterResource
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import app.omapasswd.android.R
import app.omapasswd.android.platform.AppLanguage

/** Ajustes. Por ora só o idioma do app (D11); o resto chega no grupo 7. */
@Composable
fun SettingsScreen(language: AppLanguage, onTrash: () -> Unit = {}) {
    var chosen by remember { mutableStateOf(language.current()?.let(::normalize)) }
    Column(Modifier.fillMaxSize().safeDrawingPadding().verticalScroll(rememberScrollState()).padding(vertical = 16.dp)) {
        Text(
            stringResource(R.string.nav_settings),
            style = MaterialTheme.typography.displaySmall,
            modifier = Modifier.padding(horizontal = 16.dp).semantics { heading() },
        )
        ListItem(
            headlineContent = { Text(stringResource(R.string.settings_trash)) },
            leadingContent = { Icon(painterResource(R.drawable.ic_delete), contentDescription = null) },
            modifier = Modifier.padding(top = 16.dp).clickable(role = Role.Button, onClick = onTrash),
        )
        Text(
            stringResource(R.string.settings_language),
            style = MaterialTheme.typography.titleMedium,
            color = MaterialTheme.colorScheme.primary,
            modifier = Modifier.padding(start = 16.dp, top = 24.dp, bottom = 8.dp).semantics { heading() },
        )
        Column(Modifier.selectableGroup()) {
            val options = listOf<Pair<String?, String>>(
                null to stringResource(R.string.language_system),
                "pt-BR" to stringResource(R.string.language_pt_br),
                "en" to stringResource(R.string.language_en),
            )
            options.forEach { (tag, label) ->
                ListItem(
                    headlineContent = { Text(label) },
                    leadingContent = { RadioButton(selected = chosen == tag, onClick = null) },
                    modifier = Modifier.selectable(selected = chosen == tag, role = Role.RadioButton) {
                        chosen = tag
                        language.set(tag)
                    },
                )
            }
        }
    }
}

/** "pt-BR", "pt" e "en-US" viram as opções do seletor. */
private fun normalize(tag: String): String? = AppLanguage.SUPPORTED.firstOrNull { tag.startsWith(it.substringBefore('-')) }
