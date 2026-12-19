package app.omapasswd.android.i18n

import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test
import java.io.File
import javax.xml.parsers.DocumentBuilderFactory

/** As duas línguas têm as mesmas chaves e os mesmos marcadores (tarefa 4.4, D11). */
class StringsTest {
    private data class Entry(val text: String, val translatable: Boolean)

    private fun read(dir: String): Map<String, Entry> {
        val doc = DocumentBuilderFactory.newInstance().newDocumentBuilder().parse(File("src/main/res/$dir/strings.xml"))
        val nodes = doc.getElementsByTagName("string")
        return (0 until nodes.length).associate { i ->
            val e = nodes.item(i) as org.w3c.dom.Element
            e.getAttribute("name") to Entry(e.textContent, e.getAttribute("translatable") != "false")
        }
    }

    private fun placeholders(s: String) = Regex("""%(\d+\$)?[sdf]""").findAll(s).map { it.value }.sorted().toList()

    private val en = read("values")
    private val pt = read("values-pt-rBR")

    @Test
    fun mesmasChaves() {
        val translatable = en.filterValues { it.translatable }.keys
        assertEquals("chaves que faltam ou sobram no pt-BR", translatable.sorted(), pt.keys.sorted())
    }

    @Test
    fun mesmosMarcadores() {
        for ((key, p) in pt) {
            assertEquals("marcadores de $key", placeholders(en.getValue(key).text), placeholders(p.text))
        }
    }

    @Test
    fun naoTraduziveisSoNoIngles() {
        val fixed = en.filterValues { !it.translatable }.keys
        assertTrue(fixed.none { it in pt })
    }

    @Test
    fun semTextoVazio() {
        (en + pt).forEach { (k, v) -> assertTrue("texto vazio em $k", v.text.isNotBlank()) }
    }
}
