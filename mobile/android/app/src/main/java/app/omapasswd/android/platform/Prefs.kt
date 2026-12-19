package app.omapasswd.android.platform

import android.content.SharedPreferences
import androidx.core.content.edit

/** Preferências simples do app; sem segredos (D3: fora do backup). */
interface Prefs {
    fun getString(key: String): String?
    fun putString(key: String, value: String?)
    fun getLong(key: String): Long?
    fun putLong(key: String, value: Long?)
    fun getBoolean(key: String, default: Boolean): Boolean
    fun putBoolean(key: String, value: Boolean)
}

class SharedPrefs(private val sp: SharedPreferences) : Prefs {
    override fun getString(key: String) = sp.getString(key, null)
    override fun putString(key: String, value: String?) = sp.edit { if (value == null) remove(key) else putString(key, value) }
    override fun getLong(key: String) = if (sp.contains(key)) sp.getLong(key, 0) else null
    override fun putLong(key: String, value: Long?) = sp.edit { if (value == null) remove(key) else putLong(key, value) }
    override fun getBoolean(key: String, default: Boolean) = sp.getBoolean(key, default)
    override fun putBoolean(key: String, value: Boolean) = sp.edit { putBoolean(key, value) }
}

/** Em memória, para os testes. */
class MemoryPrefs : Prefs {
    private val map = mutableMapOf<String, Any>()
    override fun getString(key: String) = map[key] as? String
    override fun putString(key: String, value: String?) { if (value == null) map.remove(key) else map[key] = value }
    override fun getLong(key: String) = map[key] as? Long
    override fun putLong(key: String, value: Long?) { if (value == null) map.remove(key) else map[key] = value }
    override fun getBoolean(key: String, default: Boolean) = map[key] as? Boolean ?: default
    override fun putBoolean(key: String, value: Boolean) { map[key] = value }
}
