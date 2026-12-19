package app.omapasswd.android.ui

import android.content.res.Resources
import app.omapasswd.android.R
import app.omapasswd.ffi.FfiException

/**
 * O texto para o usuário de um erro do FFI (D11). O Rust devolve códigos;
 * a tradução fica aqui, e o `when` exaustivo obriga a traduzir um código novo.
 */
fun FfiException.userMessage(res: Resources): String = when (this) {
    is FfiException.BadCredentials -> res.getString(R.string.error_bad_credentials)
    is FfiException.TooSoon -> res.getString(R.string.error_too_soon, ((waitMs + 999uL) / 1000uL).toInt())
    is FfiException.NeedsConfirmation -> res.getString(R.string.error_needs_confirmation, fingerprint)
    is FfiException.FingerprintMismatch -> res.getString(R.string.error_fingerprint_mismatch)
    is FfiException.SecretKeyFormat -> res.getString(R.string.error_secret_key_format)
    is FfiException.WeakKdf -> res.getString(R.string.error_weak_kdf)
    is FfiException.InviteRejected -> res.getString(R.string.error_invite_rejected)
    is FfiException.EmailTaken -> res.getString(R.string.error_email_taken)
    is FfiException.SecondFactorRequired -> res.getString(R.string.error_second_factor_required)
    is FfiException.Unavailable -> res.getString(R.string.error_unavailable)
    is FfiException.Server -> res.getString(R.string.error_server, status.toInt())
    is FfiException.NoAccount -> res.getString(R.string.error_no_account)
    is FfiException.DeviceUnreadable -> res.getString(R.string.error_device_unreadable)
    is FfiException.Locked -> res.getString(R.string.error_locked)
    is FfiException.PasswordRequired -> res.getString(R.string.error_password_required)
    is FfiException.NotFound -> res.getString(R.string.error_not_found)
    is FfiException.Invalid -> res.getString(R.string.error_invalid)
    is FfiException.ReadOnly -> res.getString(R.string.error_read_only)
    is FfiException.NeedsPassphrase -> res.getString(R.string.error_needs_passphrase)
    is FfiException.WrongPassphrase -> res.getString(R.string.error_wrong_passphrase)
    is FfiException.KeyChanged -> res.getString(R.string.error_key_changed)
    is FfiException.Sync -> res.getString(R.string.error_sync)
    is FfiException.Store -> res.getString(R.string.error_store)
    is FfiException.Internal -> res.getString(R.string.error_internal)
}

/** Qualquer falha: as do FFI traduzidas, as outras com a mensagem genérica. */
fun Throwable.userMessage(res: Resources): String =
    (this as? FfiException)?.userMessage(res) ?: res.getString(R.string.error_internal)
