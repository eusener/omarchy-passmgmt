//! Envelope AEAD versionado.
//!
//! Formato (bytes):
//!
//! ```text
//! versão (1) | propósito (1) | nonce (24) | texto cifrado + tag (16)
//! ```
//!
//! O texto em claro dentro do envelope é `tamanho (u32 BE) | dados | zeros`,
//! preenchido até um múltiplo de 256 bytes quando `Padding::Bucket256`, para
//! não revelar o tamanho exato dos itens ao servidor.
//!
//! Os dados autenticados (AAD) são o cabeçalho, o rótulo de domínio do
//! propósito e cada parte do contexto com prefixo de tamanho, o que impede que
//! um texto cifrado seja aceito com outro propósito, em outro cofre ou item, ou
//! com outra versão.

use chacha20poly1305::aead::{Aead, KeyInit, Payload};
use chacha20poly1305::{XChaCha20Poly1305, XNonce};
use zeroize::Zeroizing;

use super::purpose::domain_label;
use super::{CryptoError, Purpose, Result, SymmetricKey, random_array};

/// Versão atual do formato do envelope.
pub const VERSION: u8 = 1;
const HEADER: usize = 2;
const NONCE: usize = 24;
const TAG: usize = 16;
/// Tamanho do bloco de preenchimento.
pub const BUCKET: usize = 256;

/// Como preencher o texto em claro antes de cifrar.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Padding {
    /// Sem preenchimento além do prefixo de tamanho.
    None,
    /// Até um múltiplo de 256 bytes.
    Bucket256,
}

/// Um envelope cifrado, serializado como bytes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Envelope(Vec<u8>);

impl Envelope {
    /// Cifra `plaintext` com `key`, vinculado a `purpose` e a `context`.
    pub fn seal(
        key: &SymmetricKey,
        purpose: Purpose,
        context: &[&[u8]],
        plaintext: &[u8],
        padding: Padding,
    ) -> Result<Self> {
        let len =
            u32::try_from(plaintext.len()).map_err(|_| CryptoError::Format("grande demais"))?;
        let body_len = 4 + plaintext.len();
        let padded_len = match padding {
            Padding::None => body_len,
            Padding::Bucket256 => body_len.div_ceil(BUCKET) * BUCKET,
        };
        let mut inner = Zeroizing::new(Vec::with_capacity(padded_len));
        inner.extend_from_slice(&len.to_be_bytes());
        inner.extend_from_slice(plaintext);
        inner.resize(padded_len, 0);

        let header = [VERSION, purpose as u8];
        let nonce: [u8; NONCE] = random_array()?;
        let aad = associated_data(&header, purpose, context);
        let cipher = XChaCha20Poly1305::new(&(*key.expose()).into());
        let ciphertext = cipher
            .encrypt(
                &XNonce::from(nonce),
                Payload {
                    msg: &inner,
                    aad: &aad,
                },
            )
            .map_err(|_| CryptoError::Format("falha ao cifrar"))?;

        let mut out = Vec::with_capacity(HEADER + NONCE + ciphertext.len());
        out.extend_from_slice(&header);
        out.extend_from_slice(&nonce);
        out.extend_from_slice(&ciphertext);
        Ok(Self(out))
    }

    /// Decifra e confere propósito e contexto. Devolve os dados sem o
    /// preenchimento, numa área que é zerada ao ser liberada.
    pub fn open(
        &self,
        key: &SymmetricKey,
        purpose: Purpose,
        context: &[&[u8]],
    ) -> Result<Zeroizing<Vec<u8>>> {
        let bytes = &self.0;
        if bytes.len() < HEADER + NONCE + TAG + 4 {
            return Err(CryptoError::Format("envelope curto demais"));
        }
        if bytes[0] != VERSION {
            return Err(CryptoError::Format("versão de envelope desconhecida"));
        }
        if bytes[1] != purpose as u8 {
            return Err(CryptoError::Decrypt);
        }
        let header = [bytes[0], bytes[1]];
        let nonce: [u8; NONCE] = bytes[HEADER..HEADER + NONCE]
            .try_into()
            .expect("tamanho conferido");
        let aad = associated_data(&header, purpose, context);
        let cipher = XChaCha20Poly1305::new(&(*key.expose()).into());
        let inner = Zeroizing::new(
            cipher
                .decrypt(
                    &XNonce::from(nonce),
                    Payload {
                        msg: &bytes[HEADER + NONCE..],
                        aad: &aad,
                    },
                )
                .map_err(|_| CryptoError::Decrypt)?,
        );
        let len = u32::from_be_bytes(inner[..4].try_into().expect("tamanho conferido")) as usize;
        if 4 + len > inner.len() || inner[4 + len..].iter().any(|b| *b != 0) {
            return Err(CryptoError::Format("preenchimento inválido"));
        }
        Ok(Zeroizing::new(inner[4..4 + len].to_vec()))
    }

    pub fn from_bytes(bytes: Vec<u8>) -> Self {
        Self(bytes)
    }

    pub fn as_bytes(&self) -> &[u8] {
        &self.0
    }

    pub fn into_bytes(self) -> Vec<u8> {
        self.0
    }

    /// O propósito declarado no cabeçalho, sem decifrar.
    pub fn purpose(&self) -> Option<Purpose> {
        self.0.get(1).copied().and_then(Purpose::from_byte)
    }
}

/// `cabeçalho | len(rótulo) | rótulo | (len(parte) | parte)*`, com tamanhos em
/// u32 BE, para que partes diferentes nunca produzam o mesmo AAD.
fn associated_data(header: &[u8; HEADER], purpose: Purpose, context: &[&[u8]]) -> Vec<u8> {
    let label = domain_label(purpose);
    let mut aad = Vec::with_capacity(64);
    aad.extend_from_slice(header);
    push_part(&mut aad, label.as_bytes());
    for part in context {
        push_part(&mut aad, part);
    }
    aad
}

fn push_part(out: &mut Vec<u8>, part: &[u8]) {
    out.extend_from_slice(&(part.len() as u32).to_be_bytes());
    out.extend_from_slice(part);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key() -> SymmetricKey {
        SymmetricKey::from_bytes([7; 32])
    }

    #[test]
    fn round_trip() {
        let e = Envelope::seal(
            &key(),
            Purpose::Item,
            &[b"vault", b"item"],
            b"segredo",
            Padding::None,
        )
        .unwrap();
        let p = e.open(&key(), Purpose::Item, &[b"vault", b"item"]).unwrap();
        assert_eq!(p.as_slice(), b"segredo");
    }

    #[test]
    fn empty_plaintext_round_trips() {
        let e = Envelope::seal(&key(), Purpose::Item, &[], b"", Padding::Bucket256).unwrap();
        assert_eq!(e.open(&key(), Purpose::Item, &[]).unwrap().as_slice(), b"");
    }

    #[test]
    fn padding_hides_exact_length() {
        let a = Envelope::seal(&key(), Purpose::Item, &[], &[1; 10], Padding::Bucket256).unwrap();
        let b = Envelope::seal(&key(), Purpose::Item, &[], &[1; 200], Padding::Bucket256).unwrap();
        let c = Envelope::seal(&key(), Purpose::Item, &[], &[1; 300], Padding::Bucket256).unwrap();
        assert_eq!(a.as_bytes().len(), b.as_bytes().len());
        assert_eq!(c.as_bytes().len(), a.as_bytes().len() + BUCKET);
        assert_eq!(c.open(&key(), Purpose::Item, &[]).unwrap().len(), 300);
    }

    #[test]
    fn every_tampered_byte_fails() {
        let e = Envelope::seal(&key(), Purpose::Item, &[b"v"], b"segredo", Padding::None).unwrap();
        for i in 0..e.as_bytes().len() {
            let mut bytes = e.as_bytes().to_vec();
            bytes[i] ^= 0x01;
            let tampered = Envelope::from_bytes(bytes);
            assert!(
                tampered.open(&key(), Purpose::Item, &[b"v"]).is_err(),
                "byte {i}"
            );
        }
    }

    #[test]
    fn swapped_context_fails() {
        let e = Envelope::seal(
            &key(),
            Purpose::Item,
            &[b"vault-a", b"item-1"],
            b"x",
            Padding::None,
        )
        .unwrap();
        assert_eq!(
            e.open(&key(), Purpose::Item, &[b"vault-b", b"item-1"]),
            Err(CryptoError::Decrypt)
        );
        assert_eq!(
            e.open(&key(), Purpose::Item, &[b"vault-a", b"item-2"]),
            Err(CryptoError::Decrypt)
        );
        assert_eq!(
            e.open(&key(), Purpose::Item, &[b"vault-a"]),
            Err(CryptoError::Decrypt)
        );
        // Prefixos de tamanho: ("ab","c") e ("a","bc") não podem colidir.
        let f = Envelope::seal(&key(), Purpose::Item, &[b"ab", b"c"], b"x", Padding::None).unwrap();
        assert_eq!(
            f.open(&key(), Purpose::Item, &[b"a", b"bc"]),
            Err(CryptoError::Decrypt)
        );
    }

    #[test]
    fn swapped_purpose_fails() {
        let e = Envelope::seal(&key(), Purpose::VaultKeyGrant, &[], b"x", Padding::None).unwrap();
        assert_eq!(
            e.open(&key(), Purpose::PrivateKeys, &[]),
            Err(CryptoError::Decrypt)
        );
        // Reescrever o byte de propósito no cabeçalho também não engana o AAD.
        let mut bytes = e.as_bytes().to_vec();
        bytes[1] = Purpose::PrivateKeys as u8;
        assert_eq!(
            Envelope::from_bytes(bytes).open(&key(), Purpose::PrivateKeys, &[]),
            Err(CryptoError::Decrypt)
        );
    }

    #[test]
    fn wrong_key_fails() {
        let e = Envelope::seal(&key(), Purpose::Item, &[], b"x", Padding::None).unwrap();
        assert_eq!(
            e.open(&SymmetricKey::from_bytes([8; 32]), Purpose::Item, &[]),
            Err(CryptoError::Decrypt)
        );
    }

    #[test]
    fn unknown_version_is_rejected() {
        let e = Envelope::seal(&key(), Purpose::Item, &[], b"x", Padding::None).unwrap();
        let mut bytes = e.into_bytes();
        bytes[0] = 2;
        assert!(matches!(
            Envelope::from_bytes(bytes).open(&key(), Purpose::Item, &[]),
            Err(CryptoError::Format(_))
        ));
    }

    #[test]
    fn nonces_are_fresh() {
        let a = Envelope::seal(&key(), Purpose::Item, &[], b"x", Padding::None).unwrap();
        let b = Envelope::seal(&key(), Purpose::Item, &[], b"x", Padding::None).unwrap();
        assert_ne!(a, b);
    }
}
