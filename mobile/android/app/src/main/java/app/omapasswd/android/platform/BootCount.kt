package app.omapasswd.android.platform

import android.content.Context
import android.provider.Settings

/** Quantas vezes o aparelho ligou (`Settings.Global.BOOT_COUNT`); `null` se ilegível (D4). */
fun interface BootCount {
    fun read(): Long?
}

class SystemBootCount(private val context: Context) : BootCount {
    override fun read(): Long? = runCatching {
        Settings.Global.getInt(context.contentResolver, Settings.Global.BOOT_COUNT).toLong()
    }.getOrNull()
}
