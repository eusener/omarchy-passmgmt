package app.omapasswd.android.lock

import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.IntentFilter
import androidx.lifecycle.DefaultLifecycleObserver
import androidx.lifecycle.LifecycleOwner
import androidx.lifecycle.ProcessLifecycleOwner
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.delay
import kotlinx.coroutines.isActive
import kotlinx.coroutines.launch

/**
 * Liga os gatilhos do Android ao [AutoLock] (D5): `ON_STOP` do processo,
 * `ACTION_SCREEN_OFF` e um relógio de inatividade.
 */
object LockTriggers {
    private const val TICK_MS = 15_000L

    fun install(context: Context, autoLock: AutoLock, scope: CoroutineScope) {
        ProcessLifecycleOwner.get().lifecycle.addObserver(object : DefaultLifecycleObserver {
            override fun onStart(owner: LifecycleOwner) = autoLock.returned()
            override fun onStop(owner: LifecycleOwner) = autoLock.left()
        })
        context.registerReceiver(
            object : BroadcastReceiver() {
                override fun onReceive(c: Context, intent: Intent) = autoLock.screenOff()
            },
            IntentFilter(Intent.ACTION_SCREEN_OFF),
        )
        scope.launch {
            while (isActive) {
                delay(TICK_MS)
                autoLock.tick()
            }
        }
    }
}
