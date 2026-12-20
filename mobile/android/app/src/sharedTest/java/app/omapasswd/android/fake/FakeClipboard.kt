package app.omapasswd.android.fake

import app.omapasswd.android.clip.ClearScheduler
import app.omapasswd.android.clip.ClipboardPort

/** A área de transferência do aparelho; `background` simula o Android escondendo o conteúdo. */
class FakeClipboard : ClipboardPort, ClearScheduler {
    var text: String? = null
        private set
    var sensitive = false
        private set
    var label: String? = null
        private set
    var background = false
    val scheduled = mutableListOf<Long>()
    private val listeners = mutableListOf<() -> Unit>()

    override fun setSensitive(label: String, text: String) {
        this.label = label
        this.text = text
        sensitive = true
        listeners.forEach { it() }
    }

    /** Outro app copiou algo. */
    fun copyFromOtherApp(text: String) {
        this.text = text
        sensitive = false
        listeners.forEach { it() }
    }

    override fun clear() {
        text = null
        sensitive = false
    }

    override fun read() = if (background) null else text

    override fun onChanged(listener: () -> Unit) {
        listeners += listener
    }

    override fun schedule(delayMs: Long) {
        scheduled += delayMs
    }
}
