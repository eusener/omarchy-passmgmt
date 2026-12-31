package app.omapasswd.android.ui.generator

import androidx.compose.runtime.remember
import androidx.compose.material3.SliderState
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.semantics.stateDescription
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.background
import androidx.compose.material3.SliderDefaults
import androidx.compose.material3.ExperimentalMaterial3Api
import app.omapasswd.android.ui.components.SecondaryButton
import app.omapasswd.android.ui.components.SmallButton
import app.omapasswd.android.ui.components.HeroShadow
import app.omapasswd.android.ui.components.StrengthBar
import app.omapasswd.android.ui.components.Segments
import app.omapasswd.android.ui.components.LockButton
import app.omapasswd.android.ui.components.readingWidth
import app.omapasswd.android.ui.components.SecretText
import app.omapasswd.android.ui.components.LayerRow
import app.omapasswd.android.ui.components.LayerGroup
import app.omapasswd.android.ui.components.LayerCard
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
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Button
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Slider
import androidx.compose.material3.Switch
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.semantics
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
        Modifier.fillMaxSize().safeDrawingPadding().verticalScroll(rememberScrollState()).padding(16.dp).readingWidth(),
        verticalArrangement = Arrangement.spacedBy(16.dp),
    ) {
        Row(Modifier.heightIn(min = 48.dp), verticalAlignment = Alignment.CenterVertically) {
            Text(
                stringResource(R.string.nav_generator),
                style = MaterialTheme.typography.headlineLarge,
                modifier = Modifier.weight(1f).semantics { heading() },
            )
            LockButton(onLock)
        }
        Segments(listOf(false to stringResource(R.string.gen_password), true to stringResource(R.string.gen_phrase)), vm.phrase, vm::mode)
        LayerCard(hero = true, elevation = HeroShadow) {
            SecretText(
                vm.value,
                style = MaterialTheme.typography.headlineSmall,
                // Duas linhas sempre: os botões não pulam a cada senha.
                modifier = Modifier.heightIn(min = 64.dp).semantics { liveRegion = LiveRegionMode.Polite },
            )
            StrengthBar(vm.strength)
            // Com fonte grande os dois botões não cabem lado a lado: o segundo desce.
            FlowRow(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(8.dp, Alignment.End)) {
                SmallButton(stringResource(R.string.gen_again), vm::generate)
                val what = stringResource(if (vm.phrase) R.string.gen_phrase else R.string.gen_password)
                Button(onClick = { copy(what, vm.value) }) { Text(stringResource(R.string.gen_copy)) }
            }
        }
        LayerGroup {
            if (vm.phrase) {
                row {
                    NumberRow(R.string.gen_words, vm.words, 3..10, vm::words)
                }
                row {
                    Column(Modifier.padding(horizontal = 24.dp, vertical = 16.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                        Text(stringResource(R.string.gen_separator), style = MaterialTheme.typography.bodyLarge)
                        Segments(
                            listOf("-" to R.string.gen_sep_dash, " " to R.string.gen_sep_space, "." to R.string.gen_sep_dot).map { (sep, label) -> sep to stringResource(label) },
                            vm.separator,
                            vm::separator,
                            container = MaterialTheme.colorScheme.surfaceContainerHighest,
                        )
                    }
                }
                row { Toggle(R.string.gen_capitalize, vm.capitalize, vm::capitalize) }
                row { Toggle(R.string.gen_digit_end, vm.digitEnd, vm::digitEnd) }
            } else {
                row {
                    NumberRow(R.string.gen_length, vm.length, 8..64, vm::length)
                }
                row { Toggle(R.string.gen_upper, vm.upper, vm::upper) }
                row { Toggle(R.string.gen_digits, vm.digits, vm::digits) }
                row { Toggle(R.string.gen_symbols, vm.symbols, vm::symbols) }
                row { Toggle(R.string.gen_avoid, vm.avoid, vm::avoid) }
            }
        }
        SecondaryButton(stringResource(R.string.gen_save_login), { onSaveAsLogin(vm.value) }, icon = R.drawable.ic_add)
    }
}

/** Um número de [range]: o nome, o valor à direita e a barra embaixo. */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
private fun NumberRow(label: Int, value: Int, range: IntRange, onChange: (Int) -> Unit) {
    val name = stringResource(label)
    val state = remember(range.first, range.last) { SliderState(value.toFloat(), 0, range.first.toFloat()..range.last.toFloat()) }
    Column(Modifier.fillMaxWidth().padding(start = 24.dp, end = 24.dp, top = 16.dp, bottom = 8.dp)) {
        Row {
            Text(name, style = MaterialTheme.typography.bodyLarge, modifier = Modifier.weight(1f))
            Text("$value", style = MaterialTheme.typography.bodyLarge, fontWeight = FontWeight.Medium)
        }
        Slider(
            state = state,
            onValueChange = { v: Float ->
                state.value = v
                v.roundToInt().let { if (it != value) onChange(it) }
            },
            modifier = Modifier.semantics {
                contentDescription = name
                stateDescription = "$value"
            },
            thumb = { Box(Modifier.size(20.dp).background(MaterialTheme.colorScheme.primary, CircleShape)) },
            track = {
                SliderDefaults.Track(
                    it,
                    Modifier.height(8.dp),
                    drawStopIndicator = null,
                    colors = SliderDefaults.colors(inactiveTrackColor = MaterialTheme.colorScheme.surfaceContainerHighest),
                    thumbTrackGapSize = 0.dp,
                )
            },
        )
    }
}

@Composable
private fun Toggle(label: Int, checked: Boolean, onChange: (Boolean) -> Unit) = LayerRow(
    stringResource(label),
    Modifier.toggleable(checked, role = Role.Switch, onValueChange = onChange),
    trailing = { Switch(checked = checked, onCheckedChange = null) },
    titleStyle = MaterialTheme.typography.bodyLarge,
    end = 24.dp,
)
