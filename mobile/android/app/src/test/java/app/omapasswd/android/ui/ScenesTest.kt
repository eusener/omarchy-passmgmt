package app.omapasswd.android.ui

import androidx.compose.ui.semantics.SemanticsActions
import androidx.compose.ui.semantics.SemanticsNode
import androidx.compose.ui.semantics.SemanticsProperties
import androidx.compose.ui.semantics.getOrNull
import androidx.compose.ui.test.hasClickAction
import androidx.compose.ui.test.hasText
import androidx.compose.ui.test.isRoot
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.compose.ui.test.performScrollTo
import androidx.compose.ui.text.TextLayoutResult
import androidx.compose.ui.text.style.TextOverflow
import app.omapasswd.android.ui.theme.RobotoMono
import com.github.takahirom.roborazzi.captureRoboImage
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Assume.assumeNotNull
import org.junit.Assume.assumeTrue
import org.junit.Rule
import org.junit.Test
import org.junit.rules.ExternalResource
import org.junit.rules.RuleChain
import org.junit.rules.TestRule
import org.junit.runner.RunWith
import org.robolectric.ParameterizedRobolectricTestRunner
import org.robolectric.RuntimeEnvironment
import org.robolectric.annotation.GraphicsMode

/** Aplica o idioma, o tamanho de tela e a fonte antes de a activity do teste abrir. */
abstract class ScenesBase(private val qualifiers: String, private val fontScale: Float = 1f) {
    protected val compose = createComposeRule()
    protected val app = AppHarness(compose)

    private val device = object : ExternalResource() {
        override fun before() {
            RuntimeEnvironment.setQualifiers(qualifiers)
            RuntimeEnvironment.setFontScale(fontScale)
        }
    }

    @get:Rule val rules: TestRule = RuleChain.outerRule(device).around(compose)

    /** Todos os nós de todas as janelas (menus e folhas têm a sua). */
    protected fun nodes(): List<SemanticsNode> {
        val out = mutableListOf<SemanticsNode>()
        fun visit(n: SemanticsNode) {
            out += n
            n.children.forEach(::visit)
        }
        compose.onAllNodes(isRoot(), useUnmergedTree = true).fetchSemanticsNodes().forEach(::visit)
        return out
    }
}

private const val EN = "en-rUS-"
private const val PT = "pt-rBR-"

/** As capturas das telas sem mockup próprio, em claro e escuro. */
@RunWith(ParameterizedRobolectricTestRunner::class)
@GraphicsMode(GraphicsMode.Mode.NATIVE)
class SceneCapturesTest(private val scene: Scene, private val theme: String) : ScenesBase(EN + PHONE) {
    companion object {
        @JvmStatic
        @ParameterizedRobolectricTestRunner.Parameters(name = "{0}_{1}")
        fun all() = SCENES.filter { it.name in CAPTURED }.flatMap { s -> listOf("light", "dark").map { arrayOf(s, it) } }
    }

    @Test
    fun captura() {
        app.dark = theme == "dark"
        scene.open(app)
        val root = compose.onAllNodes(isRoot())
        // Com uma folha aberta, a janela dela é a última.
        root[root.fetchSemanticsNodes().size - 1].captureRoboImage("src/test/screenshots/${scene.name}_$theme.png")
    }
}

/** A força do fundo de cada tela com o cofre aberto (D4). */
@RunWith(ParameterizedRobolectricTestRunner::class)
class SceneReliefTest(private val scene: Scene) : ScenesBase(EN + PHONE) {
    companion object {
        @JvmStatic
        @ParameterizedRobolectricTestRunner.Parameters(name = "{0}")
        fun all() = SCENES.filter { it.relief != null }.map { arrayOf(it) }
    }

    @Test
    fun forcaDoFundo() {
        app.onlyTabs = true
        scene.open(app)
        assertEquals(scene.relief, app.relief)
    }
}

/** No tablet, o conteúdo de cada tela tem a largura de leitura (D6). */
@RunWith(ParameterizedRobolectricTestRunner::class)
class SceneWidthTest(private val scene: Scene) : ScenesBase(EN + TABLET) {
    companion object {
        /** A barra lateral das abas. */
        private const val RAIL = 100

        /** Onde a lista já terminou, e o painel do item ainda não tem conteúdo. */
        private const val LIST = 500f

        @JvmStatic
        @ParameterizedRobolectricTestRunner.Parameters(name = "{0}")
        fun all() = SCENES.filter { it.maxWidth != null }.map { arrayOf(it) }
    }

    @Test
    fun larguraDeLeitura() {
        scene.open(app)
        val density = compose.density.density
        // Com o item aberto, a lista fica ao lado: só interessa o painel dele.
        val from = if (scene.name == "item") {
            LIST
        } else if (scene.relief != null) {
            RAIL.toFloat()
        } else {
            0f
        }
        val content = nodes().filter { n ->
            val c = n.config
            val counts = c.contains(SemanticsProperties.Text) || c.contains(SemanticsActions.OnClick) || c.contains(SemanticsActions.SetText)
            counts && n.boundsInRoot.width > 0 && n.boundsInRoot.left / density >= from &&
                // A seta de voltar fica de propósito para fora da coluna, alinhada pelo desenho.
                (listOf(n) + n.children).none { it.config.getOrNull(SemanticsProperties.ContentDescription)?.contains("Back") == true }
        }
        val width = (content.maxOf { it.boundsInRoot.right } - content.minOf { it.boundsInRoot.left }) / density
        assertTrue("${scene.name}: $width dp", width <= scene.maxWidth!! + 0.5f)
    }
}

/** Com a fonte em 200%, nada é cortado nem partido no meio da palavra (D8). */
@RunWith(ParameterizedRobolectricTestRunner::class)
class SceneFontTest(private val scene: Scene, private val lang: String, tablet: Boolean) :
    ScenesBase((if (lang == "pt") PT else EN) + (if (tablet) TABLET else PHONE), fontScale = 2f) {
    companion object {
        @JvmStatic
        @ParameterizedRobolectricTestRunner.Parameters(name = "{0}_{1}_tablet={2}")
        fun all() = listOf("en", "pt").flatMap { l ->
            SCENES.map { arrayOf(it, l, false) } + listOf(arrayOf(SCENES.single { it.name == "item" }, l, true))
        }
    }

    @Test
    fun textosInteiros() {
        scene.open(app)
        val problems = nodes().mapNotNull(::textProblem)
        assertTrue(problems.joinToString("\n"), problems.isEmpty())
    }

    @Test
    fun ultimaAcaoAlcancada() {
        assumeNotNull(scene.last)
        scene.open(app)
        val all = compose.onAllNodes(hasText(app.s(scene.last!!)) and hasClickAction())
        assumeTrue(all.fetchSemanticsNodes().isNotEmpty() || error("${scene.name}: ação ausente"))
        runCatching { all[0].performScrollTo() }
        val node = all.fetchSemanticsNodes().first()
        assertTrue("${scene.name}: ação fora da tela", node.boundsInRoot.height > 0)
    }
}

/** O que há de errado com o texto de [node], se houver: cortado ou partido no meio de uma palavra. */
fun textProblem(node: SemanticsNode): String? {
    val results = mutableListOf<TextLayoutResult>()
    node.config.getOrNull(SemanticsActions.GetTextLayoutResult)?.action?.invoke(results)
    val layout = results.firstOrNull() ?: return null
    val input = layout.layoutInput
    val text = input.text.text
    // Títulos e nomes podem ter reticências; segredos quebram em qualquer ponto.
    if (input.overflow == TextOverflow.Ellipsis || input.style.fontFamily == RobotoMono) return null
    if (node.config.contains(SemanticsActions.SetText)) return null
    val wide = (0 until layout.lineCount).maxOf { layout.getLineRight(it) - layout.getLineLeft(it) }
    val tall = layout.getLineBottom(layout.lineCount - 1) - layout.getLineTop(0)
    if (wide > node.size.width + 1 || tall > node.size.height + 1) return "cortado: \"$text\""
    for (line in 0 until layout.lineCount - 1) {
        val end = layout.getLineEnd(line)
        if (end !in 1 until text.length || !text[end - 1].isLetterOrDigit() || !text[end].isLetterOrDigit()) continue
        val start = text.lastIndexOfAny(charArrayOf(' ', '\n'), end - 1) + 1
        val stop = text.indexOfAny(charArrayOf(' ', '\n'), end).let { if (it < 0) text.length else it }
        val word = text.substring(start, stop)
        // Endereços não têm onde quebrar.
        if ('@' in word || '.' in word.trimEnd('.') || "://" in word) continue
        return "partido: \"${text.substring(start, end)}|${text.substring(end, stop)}\" em \"$text\""
    }
    return null
}
