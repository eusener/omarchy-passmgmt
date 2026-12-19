package app.omapasswd.android.fake

import app.omapasswd.ffi.FfiException
import app.omapasswd.ffi.TotpInfo
import java.net.URI
import java.net.URLDecoder
import javax.crypto.Mac
import javax.crypto.spec.SecretKeySpec

/** TOTP (RFC 6238) para o falso: o segredo em base32 ou um `otpauth://`. */
internal data class TotpSpec(val secret: ByteArray, val info: TotpInfo) {
    fun code(epochMs: Long): String {
        val counter = epochMs / 1000 / info.periodSecs.toLong()
        val mac = Mac.getInstance("HmacSHA1").apply { init(SecretKeySpec(secret, "HmacSHA1")) }
        val h = mac.doFinal(ByteArray(8) { i -> (counter ushr (56 - 8 * i)).toByte() })
        val o = h.last().toInt() and 0xf
        val bin = ((h[o].toInt() and 0x7f) shl 24) or ((h[o + 1].toInt() and 0xff) shl 16) or
            ((h[o + 2].toInt() and 0xff) shl 8) or (h[o + 3].toInt() and 0xff)
        var mod = 1
        repeat(info.digits.toInt()) { mod *= 10 }
        return (bin % mod).toString().padStart(info.digits.toInt(), '0')
    }

    companion object {
        fun parse(text: String): TotpSpec {
            val t = text.trim()
            if (!t.startsWith("otpauth://", ignoreCase = true)) {
                return TotpSpec(base32(t), TotpInfo(null, null, 6u, 30uL))
            }
            val uri = URI(t)
            if (uri.host != "totp") throw FfiException.Invalid("só TOTP")
            val q = (uri.rawQuery ?: "").split('&').filter { it.contains('=') }.associate {
                val (k, v) = it.split('=', limit = 2)
                k.lowercase() to URLDecoder.decode(v, "UTF-8")
            }
            val label = URLDecoder.decode(uri.rawPath.trimStart('/'), "UTF-8")
            val (labelIssuer, account) = if (':' in label) label.substringBefore(':') to label.substringAfter(':').trim() else null to label
            val secret = q["secret"] ?: throw FfiException.Invalid("sem segredo")
            return TotpSpec(
                base32(secret),
                TotpInfo(
                    issuer = q["issuer"] ?: labelIssuer,
                    account = account.ifEmpty { null },
                    digits = (q["digits"]?.toUIntOrNull() ?: 6u),
                    periodSecs = (q["period"]?.toULongOrNull() ?: 30uL),
                ),
            )
        }

        private fun base32(s: String): ByteArray {
            val alphabet = "ABCDEFGHIJKLMNOPQRSTUVWXYZ234567"
            val clean = s.uppercase().filterNot { it == ' ' || it == '=' || it == '-' }
            if (clean.isEmpty() || clean.any { it !in alphabet }) throw FfiException.Invalid("segredo inválido")
            var buffer = 0
            var bits = 0
            val out = mutableListOf<Byte>()
            for (c in clean) {
                buffer = (buffer shl 5) or alphabet.indexOf(c)
                bits += 5
                if (bits >= 8) {
                    out += (buffer shr (bits - 8)).toByte()
                    bits -= 8
                }
            }
            return out.toByteArray()
        }
    }

    override fun equals(other: Any?) = other is TotpSpec && secret.contentEquals(other.secret) && info == other.info
    override fun hashCode() = secret.contentHashCode() * 31 + info.hashCode()
}
