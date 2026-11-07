//! Embrulho de uma chave simétrica para uma chave pública X-Wing.
//!
//! ```text
//! (ct, ss) = X-Wing.Encaps(pk_destinatário)
//! kek      = HKDF-SHA256(salt = ct, ikm = ss, info = "omapasswd/v1/<propósito>")
//! embrulho = ct | Envelope(kek, propósito, contexto, chave)
//! ```
//!
//! É o que entrega uma chave de cofre a um membro (inclusive à própria conta,
//! no cofre Pessoal). O contexto vincula o embrulho a cofre, época,
//! destinatário e concedente; a assinatura do concedente sobre a entrega é
//! acrescentada pelo log de membros (`vault::grant`).

use hkdf::Hkdf;
use sha2::Sha256;
use zeroize::Zeroizing;

use super::envelope::Padding;
use super::kem::{CIPHERTEXT_SIZE, XWingCiphertext, XWingPublicKey, XWingSecretKey};
use super::purpose::domain_label;
use super::{CryptoError, Envelope, Purpose, Result, SymmetricKey};

/// Embrulha `key` para `recipient`.
pub fn seal_for(
    recipient: &XWingPublicKey,
    purpose: Purpose,
    context: &[&[u8]],
    key: &SymmetricKey,
) -> Result<Vec<u8>> {
    let (ct, ss) = recipient.encapsulate()?;
    let kek = derive_kek(&ct, ss.expose(), purpose)?;
    let env = Envelope::seal(&kek, purpose, context, key.expose(), Padding::None)?;
    let mut out = Vec::with_capacity(CIPHERTEXT_SIZE + env.as_bytes().len());
    out.extend_from_slice(ct.as_bytes());
    out.extend_from_slice(env.as_bytes());
    Ok(out)
}

/// Desembrulha uma chave embrulhada por [`seal_for`].
pub fn open_with(
    secret: &XWingSecretKey,
    purpose: Purpose,
    context: &[&[u8]],
    wrapped: &[u8],
) -> Result<SymmetricKey> {
    if wrapped.len() <= CIPHERTEXT_SIZE {
        return Err(CryptoError::Format("embrulho curto demais"));
    }
    let ct = XWingCiphertext::from_bytes(&wrapped[..CIPHERTEXT_SIZE])?;
    let ss = secret.decapsulate(&ct);
    let kek = derive_kek(&ct, ss.expose(), purpose)?;
    let env = Envelope::from_bytes(wrapped[CIPHERTEXT_SIZE..].to_vec());
    let bytes = env.open(&kek, purpose, context)?;
    let arr: [u8; 32] = bytes
        .as_slice()
        .try_into()
        .map_err(|_| CryptoError::Format("chave embrulhada com tamanho errado"))?;
    Ok(SymmetricKey::from_bytes(arr))
}

fn derive_kek(ct: &XWingCiphertext, ss: &[u8; 32], purpose: Purpose) -> Result<SymmetricKey> {
    let hk = Hkdf::<Sha256>::new(Some(ct.as_bytes()), ss);
    let mut kek = Zeroizing::new([0u8; 32]);
    hk.expand(domain_label(purpose).as_bytes(), kek.as_mut())
        .map_err(|_| CryptoError::Format("hkdf"))?;
    Ok(SymmetricKey::from_bytes(*kek))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip_and_context_binding() {
        let sk = XWingSecretKey::generate().unwrap();
        let pk = sk.public_key();
        let key = SymmetricKey::generate().unwrap();
        let ctx: &[&[u8]] = &[b"vault-1", b"epoch-0", b"to-a", b"from-a"];
        let wrapped = seal_for(&pk, Purpose::VaultKeyGrant, ctx, &key).unwrap();
        assert_eq!(
            open_with(&sk, Purpose::VaultKeyGrant, ctx, &wrapped).unwrap(),
            key
        );

        let other_ctx: &[&[u8]] = &[b"vault-1", b"epoch-1", b"to-a", b"from-a"];
        assert!(open_with(&sk, Purpose::VaultKeyGrant, other_ctx, &wrapped).is_err());
        assert!(open_with(&sk, Purpose::EpochChain, ctx, &wrapped).is_err());
        let stranger = XWingSecretKey::generate().unwrap();
        assert!(open_with(&stranger, Purpose::VaultKeyGrant, ctx, &wrapped).is_err());
    }
}
