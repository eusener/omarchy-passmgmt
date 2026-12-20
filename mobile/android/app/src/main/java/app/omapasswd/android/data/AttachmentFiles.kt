package app.omapasswd.android.data

import android.os.ParcelFileDescriptor
import app.omapasswd.ffi.AttachmentInfo
import java.io.File

/** O limite do `core` (`MAX_ATTACHMENT_BYTES`). */
const val MAX_ATTACHMENT_BYTES = 50L * 1024 * 1024

class AttachmentTooLargeException(val size: Long) : Exception("anexo de $size bytes")

class NoSpaceException : Exception("sem espaço")

/** Um arquivo escolhido no seletor do sistema. */
class PickedFile(val name: String, val size: Long, val open: () -> ParcelFileDescriptor)

/**
 * Anexar, abrir e salvar anexos (D9). O FFI recebe descritores de arquivo;
 * aqui fica o que depende do Android: o limite antes de ler, o espaço livre e
 * a cópia decifrada em `filesDir/open/`.
 */
class AttachmentFiles(private val client: VaultClient, private val openDir: File?) {
    suspend fun add(vaultId: String, itemId: String, file: PickedFile): AttachmentInfo {
        if (file.size > MAX_ATTACHMENT_BYTES) throw AttachmentTooLargeException(file.size)
        return client.addAttachment(vaultId, itemId, file.name, file.open().detachFd())
    }

    /** Decifra numa pasta privada para abrir em outro app; some ao travar. */
    suspend fun decryptForOpening(vaultId: String, itemId: String, att: AttachmentInfo): File {
        val root = openDir ?: throw IllegalStateException("sem pasta de abertura")
        val dir = File(root, att.id).apply { mkdirs() }
        if (dir.usableSpace < att.size.toLong() + SPACE_MARGIN) throw NoSpaceException()
        val file = File(dir, safeName(att.fileName))
        try {
            val pfd = ParcelFileDescriptor.open(
                file,
                ParcelFileDescriptor.MODE_WRITE_ONLY or ParcelFileDescriptor.MODE_CREATE or ParcelFileDescriptor.MODE_TRUNCATE,
            )
            client.saveAttachment(vaultId, itemId, att.id, pfd.detachFd())
        } catch (e: Exception) {
            dir.deleteRecursively()
            throw if (e.message?.contains("No space", ignoreCase = true) == true) NoSpaceException() else e
        }
        return file
    }

    /** Grava o anexo decifrado no destino do "Salvar como". */
    suspend fun saveTo(vaultId: String, itemId: String, att: AttachmentInfo, target: ParcelFileDescriptor) {
        client.saveAttachment(vaultId, itemId, att.id, target.detachFd())
    }

    private fun safeName(name: String) = name.replace('/', '_').replace('\\', '_').ifBlank { "anexo" }

    private companion object {
        const val SPACE_MARGIN = 1L * 1024 * 1024
    }
}
