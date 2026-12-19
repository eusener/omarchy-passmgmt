package app.omapasswd.android.platform

import android.app.LocaleManager
import android.content.Context
import android.os.LocaleList

/** O idioma só do app (D11). `null` segue o idioma do sistema. */
interface AppLanguage {
    fun current(): String?

    fun set(tag: String?)

    companion object {
        /** Os idiomas do app, na ordem do seletor. */
        val SUPPORTED = listOf("pt-BR", "en")
    }
}

/**
 * Usa o recurso nativo do Android 13+ (o `minSdk` é 34): o sistema guarda a
 * escolha, mostra o app nas configurações de idioma e recria a tela.
 */
class SystemAppLanguage(private val context: Context) : AppLanguage {
    private val manager get() = context.getSystemService(LocaleManager::class.java)

    override fun current(): String? = manager.applicationLocales.takeUnless { it.isEmpty }?.get(0)?.toLanguageTag()

    override fun set(tag: String?) {
        manager.applicationLocales = if (tag == null) LocaleList.getEmptyLocaleList() else LocaleList.forLanguageTags(tag)
    }
}
