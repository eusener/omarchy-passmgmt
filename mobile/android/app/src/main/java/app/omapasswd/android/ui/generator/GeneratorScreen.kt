package app.omapasswd.android.ui.generator

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawingPadding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.selection.toggleable
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Button
import androidx.compose.material3.FilterChip
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.SegmentedButton
import androidx.compose.material3.SegmentedButtonDefaults
import androidx.compose.material3.SingleChoiceSegmentedButtonRow
import androidx.compose.material3.Slider
import androidx.compose.material3.Switch
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.unit.dp
import androidx.lifecycle.ViewModel
import app.omapasswd.android.AppContainer
import app.omapasswd.android.R
import app.omapasswd.android.platform.Prefs
import app.omapasswd.android.ui.vault.rememberCopy
import app.omapasswd.ffi.PassphraseOptions
import app.omapasswd.ffi.PasswordOptions
import kotlin.math.roundToInt

/** Os ajustes do gerador, guardados entre usos (não há segredo neles). */
class GeneratorViewModel(private val container: AppContainer) : ViewModel() {
    private val prefs: Prefs get() = container.prefs
    var phrase by mutableStateOf(prefs.getBoolean(PHRASE, false))
        private set
    var length by mutableStateOf((prefs.getLong(LENGTH) ?: 20L).toInt())
        private set
    var upper by mutableStateOf(prefs.getBoolean(UPPER, true))
        private set
    var digits by mutableStateOf(prefs.getBoolean(DIGITS, true))
        private set
    var symbols by mutableStateOf(prefs.getBoolean(SYMBOLS, true))
        private set
    var avoid by mutableStateOf(prefs.getBoolean(AVOID, false))
        private set
    var words by mutableStateOf((prefs.getLong(WORDS) ?: 5L).toInt())
        private set
    var separator by mutableStateOf(prefs.getString(SEPARATOR) ?: "-")
        private set
    var capitalize by mutableStateOf(prefs.getBoolean(CAPITALIZE, false))
        private set
    var digitEnd by mutableStateOf(prefs.getBoolean(DIGIT_END, false))
        private set
    var value by mutableStateOf("")
        private set
    var strength by mutableStateOf(0)
        private set

    init {
        generate()
    }

    fun generate() {
        val c = container.client
        value = runCatching {
            if (phrase) {
                c.generatePassphrase(PassphraseOptions(words.toUInt(), separator, capitalize, digitEnd))
            } else {
                // Sempre com minúsculas: as outras classes somam a elas.
                c.generatePassword(PasswordOptions(length.toUInt(), lowercase = true, uppercase = upper, digits = digits, symbols = symbols, avoidAmbiguous = avoid))
            }
        }.getOrDefault("")
        strength = runCatching { c.passwordStrength(value, emptyList()).toInt() }.getOrDefault(0)
    }

    fun mode(phrase: Boolean) = set { this.phrase = phrase; prefs.putBoolean(PHRASE, phrase) }
    fun length(v: Int) = set { length = v; prefs.putLong(LENGTH, v.toLong()) }
    fun upper(v: Boolean) = set { upper = v; prefs.putBoolean(UPPER, v) }
    fun digits(v: Boolean) = set { digits = v; prefs.putBoolean(DIGITS, v) }
    fun symbols(v: Boolean) = set { symbols = v; prefs.putBoolean(SYMBOLS, v) }
    fun avoid(v: Boolean) = set { avoid = v; prefs.putBoolean(AVOID, v) }
    fun words(v: Int) = set { words = v; prefs.putLong(WORDS, v.toLong()) }
    fun separator(v: String) = set { separator = v; prefs.putString(SEPARATOR, v) }
    fun capitalize(v: Boolean) = set { capitalize = v; prefs.putBoolean(CAPITALIZE, v) }
    fun digitEnd(v: Boolean) = set { digitEnd = v; prefs.putBoolean(DIGIT_END, v) }

    private inline fun set(change: () -> Unit) {
        change()
        generate()
    }

    private companion object {
        const val PHRASE = "gen.phrase"
        const val LENGTH = "gen.length"
        const val UPPER = "gen.upper"
        const val DIGITS = "gen.digits"
        const val SYMBOLS = "gen.symbols"
        const val AVOID = "gen.avoid"
        const val WORDS = "gen.words"
        const val SEPARATOR = "gen.separator"
        const val CAPITALIZE = "gen.capitalize"
        const val DIGIT_END = "gen.digit_end"
    }
}

/** A aba Gerador, como no mockup Generator (requisito "Gerador no celular"). */
@Composable
fun GeneratorScreen(container: AppContainer, vm: GeneratorViewModel, onSaveAsLogin: (String) -> Unit, onLock: () -> Unit) {
    val copy = rememberCopy(container)
    Column(
        Modifier.fillMaxSize().safeDrawingPadding().verticalScroll(rememberScrollState()).padding(16.dp),
        verticalArrangement = Arrangement.spacedBy(16.dp),
    ) {
        Row(verticalAlignment = Alignment.CenterVertically) {
            Text(
                stringResource(R.string.nav_generator),
                style = MaterialTheme.typography.displaySmall,
                modifier = Modifier.weight(1f).semantics { heading() },
            )
            IconButton(onClick = onLock) {
                Icon(painterResource(R.drawable.ic_lock), contentDescription = stringResource(R.string.action_lock))
            }
        }
        SingleChoiceSegmentedButtonRow(Modifier.fillMaxWidth()) {
            listOf(false to R.string.gen_password, true to R.string.gen_phrase).forEachIndexed { i, (p, label) ->
                SegmentedButton(
                    selected = vm.phrase == p,
                    onClick = { vm.mode(p) },
                    shape = SegmentedButtonDefaults.itemShape(i, 2),
                ) { Text(stringResource(label)) }
            }
        }
        Column(
            Modifier.fillMaxWidth().clip(RoundedCornerShape(24.dp)).background(MaterialTheme.colorScheme.surfaceContainerHigh).padding(20.dp),
            verticalArrangement = Arrangement.spacedBy(12.dp),
        ) {
            Text(
                vm.value,
                style = MaterialTheme.typography.headlineSmall.copy(fontFamily = FontFamily.Monospace),
                modifier = Modifier.semantics { liveRegion = LiveRegionMode.Polite },
            )
            val names = listOf(R.string.strength_0, R.string.strength_1, R.string.strength_2, R.string.strength_3, R.string.strength_4)
            LinearProgressIndicator(progress = { (vm.strength + 1) / 5f }, modifier = Modifier.fillMaxWidth())
            Text(stringResource(R.string.strength_label, stringResource(names[vm.strength.coerceIn(0, 4)])), style = MaterialTheme.typography.bodySmall)
            // Com fonte grande os dois botões não cabem lado a lado: o segundo desce.
            FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                OutlinedButton(onClick = vm::generate, modifier = Modifier.heightIn(min = 48.dp)) {
                    Icon(painterResource(R.drawable.ic_sync), contentDescription = null)
                    Text(stringResource(R.string.gen_again), Modifier.padding(start = 8.dp))
                }
                val what = stringResource(if (vm.phrase) R.string.gen_phrase else R.string.gen_password)
                Button(
                    onClick = { copy(what, vm.value) },
                    modifier = Modifier.heightIn(min = 48.dp),
                ) {
                    Icon(painterResource(R.drawable.ic_content_copy), contentDescription = null)
                    Text(stringResource(R.string.gen_copy), Modifier.padding(start = 8.dp))
                }
            }
        }
        if (vm.phrase) {
            Text(stringResource(R.string.gen_words, vm.words), style = MaterialTheme.typography.labelLarge)
            Slider(value = vm.words.toFloat(), onValueChange = { vm.words(it.roundToInt()) }, valueRange = 3f..10f, steps = 6)
            Text(stringResource(R.string.gen_separator), style = MaterialTheme.typography.labelLarge)
            FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                listOf("-" to R.string.gen_sep_dash, " " to R.string.gen_sep_space, "." to R.string.gen_sep_dot).forEach { (sep, label) ->
                    FilterChip(selected = vm.separator == sep, onClick = { vm.separator(sep) }, label = { Text(stringResource(label)) })
                }
            }
            Toggle(R.string.gen_capitalize, vm.capitalize, vm::capitalize)
            Toggle(R.string.gen_digit_end, vm.digitEnd, vm::digitEnd)
        } else {
            Text(stringResource(R.string.gen_length, vm.length), style = MaterialTheme.typography.labelLarge)
            Slider(value = vm.length.toFloat(), onValueChange = { vm.length(it.roundToInt()) }, valueRange = 8f..64f, steps = 55)
            Toggle(R.string.gen_upper, vm.upper, vm::upper)
            Toggle(R.string.gen_digits, vm.digits, vm::digits)
            Toggle(R.string.gen_symbols, vm.symbols, vm::symbols)
            Toggle(R.string.gen_avoid, vm.avoid, vm::avoid)
        }
        OutlinedButton(onClick = { onSaveAsLogin(vm.value) }, modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp)) {
            Icon(painterResource(R.drawable.ic_add), contentDescription = null)
            Text(stringResource(R.string.gen_save_login), Modifier.padding(start = 8.dp))
        }
    }
}

@Composable
private fun Toggle(label: Int, checked: Boolean, onChange: (Boolean) -> Unit) {
    Row(
        Modifier.fillMaxWidth().heightIn(min = 48.dp).toggleable(checked, role = Role.Switch, onValueChange = onChange),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Text(stringResource(label), Modifier.weight(1f))
        Switch(checked = checked, onCheckedChange = null)
    }
}
