package app.omapasswd.android.probe

import android.app.Activity
import android.content.ClipData
import android.content.ClipDescription
import android.content.ClipboardManager
import android.content.Context
import android.os.Bundle
import android.os.PersistableBundle
import android.util.Log
import androidx.work.OneTimeWorkRequestBuilder
import androidx.work.WorkManager
import androidx.work.Worker
import androidx.work.WorkerParameters
import androidx.work.workDataOf
import java.util.concurrent.TimeUnit

private const val TAG = "OmaClipProbe"

/**
 * Sonda da tarefa 1.4, só no build de depuração. Dirigida por `adb shell am start`:
 * - `--es op copy --ei delay N`: copia um texto marcado como sensível e agenda a limpeza em N s;
 * - `--es op read`: lê a área de transferência quando a janela ganha foco e registra no logcat.
 */
class ClipboardProbeActivity : Activity() {
    private var op: String? = null

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        op = intent.getStringExtra("op")
        if (op == "copy") {
            val text = "omapasswd-probe-${System.currentTimeMillis()}"
            val clip = ClipData.newPlainText("probe", text)
            clip.description.extras = PersistableBundle().apply {
                putBoolean(ClipDescription.EXTRA_IS_SENSITIVE, true)
            }
            clipboard().setPrimaryClip(clip)
            val delay = intent.getIntExtra("delay", 20).toLong()
            WorkManager.getInstance(this).enqueue(
                OneTimeWorkRequestBuilder<ClipboardProbeWorker>()
                    .setInitialDelay(delay, TimeUnit.SECONDS)
                    .setInputData(workDataOf("copiedAt" to System.currentTimeMillis()))
                    .build(),
            )
            Log.i(TAG, "copy ok text=$text delay=${delay}s")
            finish()
        }
    }

    override fun onWindowFocusChanged(hasFocus: Boolean) {
        super.onWindowFocusChanged(hasFocus)
        if (hasFocus && op == "read") {
            val text = clipboard().primaryClip?.getItemAt(0)?.text
            Log.i(TAG, "read text=${text ?: "<vazio>"}")
            finish()
        }
    }

    private fun clipboard() = getSystemService(ClipboardManager::class.java)
}

class ClipboardProbeWorker(context: Context, params: WorkerParameters) : Worker(context, params) {
    override fun doWork(): Result {
        val cm = applicationContext.getSystemService(ClipboardManager::class.java)
        val waited = (System.currentTimeMillis() - inputData.getLong("copiedAt", 0)) / 1000
        Log.i(TAG, "worker antes: hasPrimaryClip=${cm.hasPrimaryClip()} desc=${cm.primaryClipDescription != null}")
        try {
            cm.clearPrimaryClip()
            Log.i(TAG, "worker clear ok after=${waited}s pid=${android.os.Process.myPid()}")
        } catch (e: Exception) {
            Log.w(TAG, "worker clear falhou after=${waited}s", e)
        }
        return Result.success()
    }
}
