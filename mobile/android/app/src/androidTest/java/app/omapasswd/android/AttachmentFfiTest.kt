package app.omapasswd.android

import android.os.ParcelFileDescriptor
import android.system.Os
import androidx.core.content.FileProvider
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import app.omapasswd.android.data.AttachmentFiles
import app.omapasswd.android.data.FfiVaultClient
import app.omapasswd.android.data.PickedFile
import app.omapasswd.android.lock.AutoLock
import app.omapasswd.android.lock.LockSettings
import app.omapasswd.android.platform.KeystoreSecretStore
import app.omapasswd.android.platform.MemoryPrefs
import app.omapasswd.ffi.EnterOutcome
import app.omapasswd.ffi.FfiException
import app.omapasswd.ffi.ItemData
import app.omapasswd.ffi.ItemRecord
import app.omapasswd.ffi.RegisterRequest
import java.io.File
import java.time.Clock
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.withTimeout
import org.junit.After
import org.junit.Assert.assertArrayEquals
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Assume.assumeTrue
import org.junit.Test
import org.junit.runner.RunWith

/**
 * Anexar, abrir e travar com o FFI de verdade (tarefa 6.6): a cópia decifrada
 * em `filesDir/open/` some ao travar. Precisa do servidor de teste, que o
 * `tools/connected-test.sh` sobe e passa pelos argumentos `serverUrl` e `invite`;
 * sem eles o teste é pulado.
 */
@RunWith(AndroidJUnit4::class)
class AttachmentFfiTest {
    private val ctx = InstrumentationRegistry.getInstrumentation().targetContext
    private val args = InstrumentationRegistry.getArguments()
    private val dir = File(ctx.cacheDir, "attach-test").apply { deleteRecursively() }
    private val alias = "omapasswd-attach-test"

    @After
    fun cleanup() {
        dir.deleteRecursively()
        File(ctx.filesDir, AppContainer.OPEN_DIR).deleteRecursively()
        KeystoreSecretStore(alias).deleteKey()
    }

    @Test
    fun anexaAbreTravaEACopiaSome() = runBlocking {
        val url = args.getString("serverUrl")
        val invite = args.getString("invite")
        assumeTrue("sem servidor de teste (use tools/connected-test.sh)", url != null && invite != null)
        Os.setenv("OMAPASSWD_TEST_KDF_FLOOR", "1", true)

        val client = FfiVaultClient.open(File(dir, "accounts"), KeystoreSecretStore(alias))
        val req = RegisterRequest(url!!, invite!!, "anexo@exemplo.com", "senha mestra de teste", null, "Emulador")
        val fp = try {
            client.register(req)
            error("devia pedir a confirmação da impressão digital")
        } catch (e: FfiException.NeedsConfirmation) {
            e.fingerprint
        }
        val out = withTimeout(120_000) { client.register(req.copy(fingerprint = fp)) }
        assertTrue(out is EnterOutcome.Done)

        val vault = client.vaults().first().vaultId
        val item = client.saveItem(
            ItemRecord(vault, "", "Documentos", "", false, emptyList(), emptyList(), emptyList(), 0, 0, false, false, ItemData.SecureNote),
        )

        // Anexar: o FFI lê pelo descritor.
        val bytes = ByteArray(200_000) { (it % 251).toByte() }
        val source = File(dir, "rg.pdf").apply { writeBytes(bytes) }
        // A pasta do app: o FileProvider só serve esta (res/xml/open_paths.xml).
        val openDir = File(ctx.filesDir, AppContainer.OPEN_DIR)
        val files = AttachmentFiles(client, openDir)
        val att = files.add(vault, item.id, PickedFile("rg.pdf", source.length()) {
            ParcelFileDescriptor.open(source, ParcelFileDescriptor.MODE_READ_ONLY)
        })
        assertEquals(bytes.size.toULong(), att.size)

        // Abrir: decifra em open/ e o FileProvider entrega uma URI para outro app.
        val opened = files.decryptForOpening(vault, item.id, att)
        assertArrayEquals(bytes, opened.readBytes())
        val uri = FileProvider.getUriForFile(ctx, ctx.packageName + ".open", opened)
        assertEquals("content", uri.scheme)
        ctx.contentResolver.openInputStream(uri)!!.use { assertArrayEquals(bytes, it.readBytes()) }

        // Travar: o cofre fecha e a cópia decifrada some.
        val lock = AutoLock(client, LockSettings(MemoryPrefs()), Clock.systemUTC(), CoroutineScope(Dispatchers.Default), openDir)
        lock.button()
        withTimeout(10_000) { while (client.isUnlocked() || openDir.exists()) kotlinx.coroutines.delay(50) }
        assertFalse(opened.exists())
        assertFalse(client.isUnlocked())
    }
}
