package app.omapasswd.android.clip

import android.content.ClipData
import android.content.ClipDescription
import android.content.ClipboardManager
import android.content.Context
import android.os.PersistableBundle
import androidx.work.CoroutineWorker
import androidx.work.ExistingWorkPolicy
import androidx.work.OneTimeWorkRequestBuilder
import androidx.work.WorkManager
import androidx.work.WorkerParameters
import app.omapasswd.android.OmapasswdApp
import java.util.concurrent.TimeUnit

class AndroidClipboardPort(context: Context) : ClipboardPort {
    private val cm = context.getSystemService(ClipboardManager::class.java)

    override fun setSensitive(label: String, text: String) {
        val clip = ClipData.newPlainText(label, text)
        clip.description.extras = PersistableBundle().apply { putBoolean(ClipDescription.EXTRA_IS_SENSITIVE, true) }
        cm.setPrimaryClip(clip)
    }

    override fun clear() = cm.clearPrimaryClip()

    override fun read(): String? {
        // Em segundo plano o Android responde "vazio" mesmo com algo lá (docs/clipboard.md).
        if (!cm.hasPrimaryClip()) return null
        return cm.primaryClip?.takeIf { it.itemCount > 0 }?.getItemAt(0)?.text?.toString()
    }

    override fun onChanged(listener: () -> Unit) = cm.addPrimaryClipChangedListener { listener() }
}

/** A limpeza no tempo, que roda até com o processo morto (tarefa 1.4). */
class WorkManagerClearScheduler(private val context: Context) : ClearScheduler {
    override fun schedule(delayMs: Long) {
        val request = OneTimeWorkRequestBuilder<ClipboardClearWorker>().setInitialDelay(delayMs, TimeUnit.MILLISECONDS).build()
        WorkManager.getInstance(context).enqueueUniqueWork(WORK, ExistingWorkPolicy.REPLACE, request)
    }

    companion object {
        const val WORK = "clipboard-clear"
    }
}

class ClipboardClearWorker(context: Context, params: WorkerParameters) : CoroutineWorker(context, params) {
    override suspend fun doWork(): Result {
        (applicationContext as OmapasswdApp).clipboard.clearIfDue()
        return Result.success()
    }
}
