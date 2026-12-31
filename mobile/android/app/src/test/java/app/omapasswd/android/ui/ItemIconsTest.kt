package app.omapasswd.android.ui

import androidx.compose.ui.semantics.SemanticsNode
import androidx.compose.ui.semantics.SemanticsProperties
import androidx.compose.ui.semantics.getOrNull
import androidx.compose.ui.test.isRoot
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.compose.ui.test.performTextReplacement
import androidx.test.ext.junit.runners.AndroidJUnit4
import app.omapasswd.android.R
import app.omapasswd.android.ui.components.symbolDrawable
import app.omapasswd.ffi.IconSymbol
import kotlinx.coroutines.runBlocking
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotEquals
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.annotation.Config

/** O ícone de cada item pelo contexto, igual em todas as telas (D7). */
@RunWith(AndroidJUnit4::class)
@Config(qualifiers = PHONE)
class ItemIconsTest {
    @get:Rule val compose = createComposeRule()
    private val app = AppHarness(compose)
    private val fake get() = app.fake
    private val titles = listOf("GitHub", "Banco Exemplo", "E-mail pessoal")

    private fun nodes(): List<SemanticsNode> {
        val out = mutableListOf<SemanticsNode>()
        fun visit(n: SemanticsNode) {
            out += n
            n.children.forEach(::visit)
        }
        compose.onAllNodes(isRoot(), useUnmergedTree = true).fetchSemanticsNodes().forEach(::visit)
        return out
    }

    private fun SemanticsNode.tag() = config.getOrNull(SemanticsProperties.TestTag)?.takeIf { it.startsWith("icon:") }

    /** O ícone desenhado logo antes de [title]. */
    private fun icon(title: String): String {
        val all = nodes()
        val at = all.indexOfFirst { n -> n.config.getOrNull(SemanticsProperties.Text)?.any { it.text == title } == true }
        return all.take(at).last { it.tag() != null }.tag()!!
    }

    private fun icons() = titles.associateWith(::icon)

    private fun back() = app.clickIcon("Back")

    @Test
    fun oMesmoIconeNasQuatroTelas() {
        fake.seedAccount()
        val p = fake.vaultId("Pessoal")
        titles.forEach { fake.login(p, it, "ana", "Mesma-Senha-Forte-123") }
        app.openVault()
        val list = icons()
        assertEquals(3, list.values.toSet().size)

        val detail = titles.associateWith { t ->
            app.click(t)
            icon(t).also { back() }
        }
        assertEquals(list, detail)

        app.tab(R.string.nav_security)
        app.click("Reused")
        assertEquals(list, icons())

        runBlocking { fake.allItems().toList().forEach { fake.deleteItem(it.vaultId, it.id) } }
        app.tab(R.string.nav_settings)
        app.reach("Trash")
        assertEquals(list, icons())
    }

    @Test
    fun mudarOTituloMudaOIcone() {
        fake.seedAccount()
        fake.login(fake.vaultId("Pessoal"), "Conta", "ana", "Mesma-Senha-Forte-123")
        app.openVault()
        val before = icon("Conta")
        app.click("Conta")
        app.clickIcon("Edit")
        app.field("Title").performTextReplacement("Netflix")
        app.click("Save")
        val detail = icon("Netflix")
        assertNotEquals(before, detail)
        back()
        assertEquals(detail, icon("Netflix"))
    }

    @Test
    fun oLeitorDeTelaNaoLeOIcone() {
        app.seed()
        app.openVault()
        val drawn = nodes().filter { it.tag() != null }
        assertEquals(6, drawn.size)
        drawn.flatMap { listOf(it) + it.children }.forEach { n ->
            val c = n.config
            assertEquals(null, c.getOrNull(SemanticsProperties.ContentDescription))
            assertEquals(null, c.getOrNull(SemanticsProperties.Text))
        }
    }

    @Test
    fun cadaSimboloTemODesenhoDele() {
        val drawables = IconSymbol.entries.map(::symbolDrawable)
        assertEquals(IconSymbol.entries.size, drawables.toSet().size)
    }
}
