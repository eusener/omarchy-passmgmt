package app.omapasswd.android

import android.app.Application
import app.omapasswd.android.lock.LockTriggers

class OmapasswdApp : Application() {
    private var current: AppContainer? = null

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
}
