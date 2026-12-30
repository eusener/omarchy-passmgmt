package app.omapasswd.android.data

import app.omapasswd.ffi.ItemKind
import app.omapasswd.ffi.ItemIcon
import app.omapasswd.ffi.Client
import app.omapasswd.ffi.ClientInterface
import app.omapasswd.ffi.PassphraseOptions
import app.omapasswd.ffi.PasswordOptions
import app.omapasswd.ffi.SecretStore
import app.omapasswd.ffi.QrMatrix
import app.omapasswd.ffi.TotpCode
import app.omapasswd.ffi.TotpInfo
import java.io.File

/**
 * O que as telas usam do cofre (D15): os métodos do `Client` do FFI, as
 * funções soltas do gerador e do TOTP e os eventos do sync. Implementado pelo
 * FFI real ([FfiVaultClient]) e, nos testes, pelo `FakeVaultClient`.
 */
interface VaultClient : ClientInterface {
    val events: ClientEvents

    fun generatePassword(options: PasswordOptions): String

    fun generatePassphrase(options: PassphraseOptions): String

    fun parseTotp(text: String): TotpInfo

    /** O código atual de um segredo 2FA ainda não salvo. */
    fun totpCode(text: String): TotpCode

    /** O ícone de um item aberto; na lista, ele já vem no resumo. */
    fun itemIcon(kind: ItemKind, title: String, site: String): ItemIcon

    /** Os módulos do QR (o do Emergency Kit), para desenhar. */
    fun qrMatrix(text: String): QrMatrix

    /** Força de 0 (fraquíssima) a 4 (forte). */
    fun passwordStrength(password: String, context: List<String>): UByte
}

/** O cliente real, sobre a biblioteca Rust. */
class FfiVaultClient private constructor(
    client: Client,
    override val events: ClientEvents,
) : VaultClient, ClientInterface by client {
    override fun generatePassword(options: PasswordOptions): String =
        app.omapasswd.ffi.generatePassword(options)

    override fun generatePassphrase(options: PassphraseOptions): String =
        app.omapasswd.ffi.generatePassphrase(options)

    override fun parseTotp(text: String): TotpInfo = app.omapasswd.ffi.parseTotp(text)

    override fun totpCode(text: String): TotpCode = app.omapasswd.ffi.totpCode(text)

    override fun itemIcon(kind: ItemKind, title: String, site: String): ItemIcon = app.omapasswd.ffi.itemIcon(kind, title, site)

    override fun qrMatrix(text: String): QrMatrix = app.omapasswd.ffi.qrMatrix(text)

    override fun passwordStrength(password: String, context: List<String>): UByte =
        app.omapasswd.ffi.passwordStrength(password, context)

    companion object {
        /** Abre o cliente sobre `accountsRoot` (D3: `filesDir/accounts`). */
        fun open(accountsRoot: File, store: SecretStore): FfiVaultClient {
            accountsRoot.mkdirs()
            val events = ClientEvents()
            return FfiVaultClient(Client(accountsRoot.path, store, events), events)
        }
    }
}
