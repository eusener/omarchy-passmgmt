package app.omapasswd.android.ui.qr

/** Os QRs que o app lê (D8). A interpretação completa fica no `core`. */
enum class QrKind {
    /** "Adicionar dispositivo" de um dispositivo já logado. */
    Pairing,

    /** O QR do Emergency Kit. */
    Kit,

    /** Um segredo de 2FA. */
    Totp,
    Unknown,
    ;

    companion object {
        const val PAIRING_PREFIX = "omapasswd-pair:1:"
        const val KIT_PREFIX = "omapasswd-kit:1:"

        fun of(text: String): QrKind {
            val t = text.trim()
            return when {
                t.startsWith(PAIRING_PREFIX) -> Pairing
                t.startsWith(KIT_PREFIX) -> Kit
                t.startsWith("otpauth://", ignoreCase = true) -> Totp
                else -> Unknown
            }
        }
    }
}
