//! Primitivas e formatos criptográficos do omapasswd.
//!
//! O protocolo está descrito em `docs/crypto.md`. Toda construção aqui usa
//! primitivas padrão (XChaCha20-Poly1305, Argon2id, HKDF-SHA256, X-Wing,
//! Ed25519 + ML-DSA-65) e todo formato carrega versão e propósito, para que
//! possa evoluir sem ambiguidade.

pub mod account;
pub mod device;
pub mod envelope;
pub mod fido;
pub mod grant;
pub mod kdf;
pub mod kem;
pub mod key;
pub mod pairing;
pub mod purpose;
pub mod recovery;
pub mod server_identity;
pub mod sign;
pub mod tls_pq;

pub use envelope::Envelope;
pub use key::SymmetricKey;
pub use purpose::Purpose;

/// Erros criptográficos. As mensagens nunca incluem material secreto.
#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum CryptoError {
    /// O texto cifrado, os dados associados ou a chave não conferem.
    #[error("falha ao decifrar: dados corrompidos ou chave incorreta")]
    Decrypt,
    /// O formato não é reconhecido (versão, propósito ou tamanho).
    #[error("formato inválido: {0}")]
    Format(&'static str),
    /// O gerador de números aleatórios do sistema falhou.
    #[error("gerador de números aleatórios indisponível")]
    Random,
    /// Parâmetros de derivação abaixo do piso de segurança.
    #[error("parâmetros de derivação abaixo do mínimo seguro")]
    WeakParameters,
    /// Uma assinatura não confere.
    #[error("assinatura inválida")]
    Signature,
    /// A senha ou a Secret Key estão em formato inválido.
    #[error("entrada inválida: {0}")]
    Input(&'static str),
}

pub type Result<T> = std::result::Result<T, CryptoError>;

/// Preenche `buf` com bytes do gerador criptográfico do sistema.
pub fn random_fill(buf: &mut [u8]) -> Result<()> {
    getrandom::fill(buf).map_err(|_| CryptoError::Random)
}

/// Um array de `N` bytes aleatórios.
pub fn random_array<const N: usize>() -> Result<[u8; N]> {
    let mut out = [0u8; N];
    random_fill(&mut out)?;
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::kdf::SecretKey;
    use super::kem::XWingSecretKey;
    use super::sign::SigningSecretKey;
    use super::*;

    /// Nenhum tipo secreto pode vazar bytes por `Debug` (logs, pânicos).
    #[test]
    fn secret_types_never_print_their_bytes() {
        let shown = [
            format!("{:?}", SymmetricKey::from_bytes([0xC3; 32])),
            format!("{:?}", SecretKey::from_bytes([0xC3; 16])),
            format!("{:?}", XWingSecretKey::from_bytes([0xC3; 32])),
            format!("{:?}", SigningSecretKey::from_bytes([0xC3; 64])),
        ];
        for s in shown {
            assert!(!s.to_lowercase().contains("c3"), "{s}");
            assert!(s.contains("oculta"), "{s}");
        }
    }
}
