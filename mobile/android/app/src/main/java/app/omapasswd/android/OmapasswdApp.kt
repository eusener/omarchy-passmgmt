package app.omapasswd.android

import android.app.Application
import android.content.Context
import app.omapasswd.android.clip.AndroidClipboardPort
import app.omapasswd.android.clip.SecureClipboard
import app.omapasswd.android.clip.WorkManagerClearScheduler
import app.omapasswd.android.lock.LockTriggers
import app.omapasswd.android.platform.SharedPrefs
import java.io.File
import java.time.Clock

class OmapasswdApp : Application() {
    private var current: AppContainer? = null

    val prefs by lazy { SharedPrefs(getSharedPreferences("omapasswd", Context.MODE_PRIVATE)) }

    /**
     * A cópia segura vive fora do container: o worker que limpa no tempo pode
     * rodar num processo novo, sem abrir o cofre.
     */
    var clipboard: SecureClipboard by LazyVar {
        SecureClipboard(AndroidClipboardPort(this), Clock.systemDefaultZone(), prefs, WorkManagerClearScheduler(this))
    }

    /**
     * Montado na primeira tela, não no `onCreate`: assim a biblioteca nativa
     * só carrega quando é usada, e os testes trocam o container antes.
     */
    var container: AppContainer
        get() = current ?: AppContainer.create(this).also {
            current = it
            LockTriggers.install(this, it.autoLock, it.appScope)
        }
        set(value) {
            current = value
        }

    override fun onCreate() {
        super.onCreate()
        // Os anexos decifrados de uma sessão anterior (processo morto) somem (D9).
        File(filesDir, AppContainer.OPEN_DIR).deleteRecursively()
    }
}

/** Uma propriedade preguiçosa que os testes podem trocar. */
class LazyVar<T>(private val init: () -> T) {
    private var value: T? = null
    operator fun getValue(thisRef: Any?, property: kotlin.reflect.KProperty<*>): T = value ?: init().also { value = it }
    operator fun setValue(thisRef: Any?, property: kotlin.reflect.KProperty<*>, v: T) {
        value = v
    }
}
