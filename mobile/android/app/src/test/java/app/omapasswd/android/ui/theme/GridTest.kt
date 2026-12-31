package app.omapasswd.android.ui.theme

import java.io.File
import org.junit.Assert.assertEquals
import org.junit.Test

/**
 * A grade e a escala, lidas do código de `ui/` (D1): medidas em múltiplos de 4,
 * cantos da lista, tamanhos de texto só no tema e segredos só em Roboto Mono.
 * Uma linha que precisa fugir da grade termina com `// fora da grade: <motivo>`.
 */
class GridTest {
    private val root = File("src/main/java/app/omapasswd/android/ui")
    private val corners = setOf(8, 12, 16, 24, 28)

    private fun problems(code: String, inTheme: Boolean = false): List<String> = code.lines().flatMapIndexed { i, raw ->
        if ("fora da grade:" in raw) return@flatMapIndexed emptyList()
        val line = raw.substringBefore("//")
        buildList {
            for (m in Regex("""(?<![\w.])(\d+(?:\.\d+)?)\.dp\b""").findAll(line)) {
                val n = m.groupValues[1].toDouble()
                if (n > 2 && n % 4 != 0.0 || n % 1 != 0.0) add("medida ${m.value}")
            }
            for (m in Regex("""RoundedCornerShape\(([^)]*)\)""").findAll(line)) {
                Regex("""(\d+)\.dp""").findAll(m.groupValues[1]).filter { it.groupValues[1].toInt() !in corners }.forEach { add("canto ${it.value}") }
            }
            if (!inTheme && Regex("""\bfontSize\b|\d\.sp\b""").containsMatchIn(line)) add("tamanho de texto fora do tema")
            if (Regex("""FontFamily\.(Monospace|Default)""").containsMatchIn(line)) add("fonte fora do app")
            if (!inTheme && Regex("""typography\.(display(Large|Medium)|headlineMedium)""").containsMatchIn(line)) add("estilo fora da escala")
        }.map { "linha ${i + 1}: $it" }
    }

    @Test
    fun oCodigoSegueAGrade() {
        val files = root.walk().filter { it.extension == "kt" }.toList()
        check(files.size > 15) { "pasta errada: ${root.absolutePath}" }
        assertEquals(emptyList<String>(), files.flatMap { f -> problems(f.readText(), f.parentFile.name == "theme").map { "${f.name}, $it" } })
    }

    @Test
    fun oTestePegaCadaDesvio() {
        for (bad in listOf("13.dp", "RoundedCornerShape(20.dp)", "Text(x, fontSize = 15.sp)", "FontFamily.Monospace", "typography.displayLarge")) {
            assertEquals(bad, 1, problems(bad).size)
        }
        for (ok in listOf("16.dp", "2.dp", "13.dp // fora da grade: motivo", "RoundedCornerShape(24.dp, 24.dp, 8.dp, 8.dp)")) {
            assertEquals(ok, 0, problems(ok).size)
        }
    }
}
