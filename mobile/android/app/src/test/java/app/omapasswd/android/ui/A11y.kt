package app.omapasswd.android.ui

import android.view.View
import androidx.compose.ui.semantics.SemanticsActions
import androidx.compose.ui.semantics.SemanticsNode
import androidx.compose.ui.semantics.SemanticsProperties
import androidx.compose.ui.semantics.getOrNull
import androidx.compose.ui.test.ComposeAccessibilityValidator
import androidx.compose.ui.test.junit4.AndroidComposeTestRule
import androidx.compose.ui.test.junit4.ComposeTestRule
import androidx.compose.ui.test.isRoot
import androidx.compose.ui.unit.dp

/**
 * Verificações de acessibilidade em toda ação dos testes de UI (tarefa 8.2).
 *
 * O `enableAccessibilityChecks()` do Compose não roda no Robolectric (só
 * registra um aviso), e o Accessibility Test Framework não enxerga os nós do
 * Compose aqui. Então, antes de cada clique ou digitação, a árvore de
 * semântica visível é conferida: todo controle tem rótulo para o leitor de
 * tela e alvo de toque de pelo menos 48 dp. Nos testes instrumentados roda o
 * ATF de verdade.
 */
fun ComposeTestRule.accessibilityChecks() {
    val rule = this
    (this as AndroidComposeTestRule<*, *>).setComposeAccessibilityValidator(
        object : ComposeAccessibilityValidator {
            override fun check(view: View) {
                // Menus, folhas e diálogos abrem outras raízes por cima da tela.
                val problems = rule.onAllNodes(isRoot()).fetchSemanticsNodes().flatMap(::accessibilityProblems)
                if (problems.isNotEmpty()) throw AssertionError("Acessibilidade:\n" + problems.joinToString("\n"))
            }
        },
    )
}

/** Os problemas de acessibilidade dos controles visíveis sob [root]. */
fun accessibilityProblems(root: SemanticsNode): List<String> {
    val min = with(root.layoutInfo.density) { 48.dp.toPx() } - 1f
    val screen = root.boundsInRoot
    val out = mutableListOf<String>()
    fun visit(node: SemanticsNode) {
        val c = node.config
        val actionable = c.contains(SemanticsActions.OnClick) || c.contains(SemanticsActions.SetText)
        val disabled = c.contains(SemanticsProperties.Disabled)
        val bounds = node.boundsInRoot
        val visible = bounds.width > 0 && bounds.height > 0 && bounds.overlaps(screen)
        if (actionable && !disabled && visible) {
            val label = listOfNotNull(
                c.getOrNull(SemanticsProperties.ContentDescription)?.joinToString(),
                c.getOrNull(SemanticsProperties.Text)?.joinToString(),
                c.getOrNull(SemanticsProperties.EditableText)?.text,
                c.getOrNull(SemanticsProperties.StateDescription),
            ).joinToString(" ").trim()
            val name = label.ifEmpty { "nó #${node.id}" }
            if (label.isEmpty()) out += "sem rótulo: nó #${node.id} em $bounds"
            // O tamanho do nó de layout inteiro: inclui o `minimumInteractiveComponentSize`
            // do Material, que aumenta o alvo sem aumentar o desenho. (O
            // `touchBoundsInRoot` não serve: o Compose já o estica para 48 dp.)
            val w = node.layoutInfo.width
            val h = node.layoutInfo.height
            // Cortado pela borda da tela (uma lista rolada) não conta.
            val clipped = bounds.top <= screen.top || bounds.bottom >= screen.bottom || bounds.left <= screen.left || bounds.right >= screen.right
            if (!clipped && (w < min || h < min)) {
                out += "alvo menor que 48 dp: \"$name\" (${w}×$h px)"
            }
        }
        node.children.forEach(::visit)
    }
    visit(root)
    return out
}
