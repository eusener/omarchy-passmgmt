//! Assinatura composta Ed25519 + ML-DSA-65.
//!
//! Uma assinatura composta só é válida se as duas metades forem válidas, então
//! ela resiste enquanto qualquer um dos dois algoritmos resistir.
//!
//! Mensagem efetivamente assinada pelas duas metades:
//!
//! ```text
//! M' = "omapasswd/v1/sig" | len(rótulo) | rótulo do propósito | SHA-256(chave pública composta) | mensagem
//! ```
//!
//! O propósito separa domínios (um registro de membros nunca vale como cabeça
//! de log, por exemplo), e o hash da chave pública impede que uma metade seja
//! recortada e reaproveitada com outra chave. O ML-DSA recebe também o rótulo
//! como `context` (FIPS 204).

use ed25519_dalek::{Signer, SigningKey, Verifier, VerifyingKey};
use libcrux_ml_dsa::ml_dsa_65;
use sha2::{Digest, Sha256};
use zeroize::{Zeroize, ZeroizeOnDrop, Zeroizing};

use super::{CryptoError, Purpose, Result, random_array};

const ED_PK: usize = 32;
const ED_SIG: usize = 64;
const MLDSA_VK: usize = 1952;
const MLDSA_SIG: usize = 3309;
pub const PUBLIC_KEY_SIZE: usize = ED_PK + MLDSA_VK;
pub const SIGNATURE_SIZE: usize = ED_SIG + MLDSA_SIG;
pub const SECRET_KEY_SIZE: usize = 64;

/// Chave secreta composta: semente Ed25519 (32) e semente ML-DSA ξ (32).
#[derive(Clone, Zeroize, ZeroizeOnDrop)]
pub struct SigningSecretKey([u8; SECRET_KEY_SIZE]);

/// Chave pública composta: `Ed25519 (32) | ML-DSA-65 (1952)`.
#[derive(Clone, PartialEq, Eq)]
pub struct SigningPublicKey(Box<[u8; PUBLIC_KEY_SIZE]>);

/// Assinatura composta: `Ed25519 (64) | ML-DSA-65 (3309)`.
#[derive(Clone, PartialEq, Eq)]
pub struct CompositeSignature(Box<[u8; SIGNATURE_SIZE]>);

impl SigningSecretKey {
    pub fn generate() -> Result<Self> {
        Ok(Self(random_array()?))
    }

    pub fn from_bytes(bytes: [u8; SECRET_KEY_SIZE]) -> Self {
        Self(bytes)
    }

    pub fn expose(&self) -> &[u8; SECRET_KEY_SIZE] {
        &self.0
    }

    fn ed(&self) -> SigningKey {
        SigningKey::from_bytes(self.0[..32].try_into().expect("tamanho fixo"))
    }

    fn mldsa(&self) -> ml_dsa_65::MLDSA65KeyPair {
        ml_dsa_65::generate_key_pair(self.0[32..].try_into().expect("tamanho fixo"))
    }

    pub fn public_key(&self) -> SigningPublicKey {
        let mut pk = Box::new([0u8; PUBLIC_KEY_SIZE]);
        pk[..ED_PK].copy_from_slice(self.ed().verifying_key().as_bytes());
        pk[ED_PK..].copy_from_slice(self.mldsa().verification_key.as_slice());
        SigningPublicKey(pk)
    }

    /// Assina `message` para `purpose`. O ML-DSA usa aleatoriedade nova
    /// (assinatura "hedged"), como recomenda o FIPS 204.
    pub fn sign(&self, purpose: Purpose, message: &[u8]) -> Result<CompositeSignature> {
        let public = self.public_key();
        let composed = Zeroizing::new(composed_message(purpose, &public, message));
        let ed_sig = self.ed().sign(&composed);
        let pair = self.mldsa();
        let rnd: [u8; 32] = random_array()?;
        let ml_sig = ml_dsa_65::sign(
            &pair.signing_key,
            &composed,
            purpose.label().as_bytes(),
            rnd,
        )
        .map_err(|_| CryptoError::Signature)?;
        let mut sig = Box::new([0u8; SIGNATURE_SIZE]);
        sig[..ED_SIG].copy_from_slice(&ed_sig.to_bytes());
        sig[ED_SIG..].copy_from_slice(ml_sig.as_slice());
        Ok(CompositeSignature(sig))
    }
}

impl std::fmt::Debug for SigningSecretKey {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("SigningSecretKey(<oculta>)")
    }
}

impl SigningPublicKey {
    pub fn from_bytes(bytes: &[u8]) -> Result<Self> {
        let arr: [u8; PUBLIC_KEY_SIZE] = bytes
            .try_into()
            .map_err(|_| CryptoError::Format("chave pública de assinatura com tamanho errado"))?;
        VerifyingKey::from_bytes(arr[..ED_PK].try_into().expect("tamanho fixo"))
            .map_err(|_| CryptoError::Format("chave pública Ed25519 inválida"))?;
        Ok(Self(Box::new(arr)))
    }

    pub fn as_bytes(&self) -> &[u8; PUBLIC_KEY_SIZE] {
        &self.0
    }

    /// Impressão digital: SHA-256 da chave pública composta.
    pub fn fingerprint(&self) -> [u8; 32] {
        Sha256::digest(self.0.as_slice()).into()
    }

    /// Verifica as duas metades. Qualquer uma inválida rejeita a assinatura.
    pub fn verify(
        &self,
        purpose: Purpose,
        message: &[u8],
        signature: &CompositeSignature,
    ) -> Result<()> {
        let composed = composed_message(purpose, self, message);
        let ed_pk = VerifyingKey::from_bytes(self.0[..ED_PK].try_into().expect("tamanho fixo"))
            .map_err(|_| CryptoError::Signature)?;
        let ed_sig = ed25519_dalek::Signature::from_bytes(
            signature.0[..ED_SIG].try_into().expect("tamanho fixo"),
        );
        let ed_ok = ed_pk.verify_strict(&composed, &ed_sig).is_ok()
            && ed_pk.verify(&composed, &ed_sig).is_ok();

        let vk = ml_dsa_65::MLDSA65VerificationKey::new(
            self.0[ED_PK..].try_into().expect("tamanho fixo"),
        );
        let ml_sig = ml_dsa_65::MLDSA65Signature::new(
            signature.0[ED_SIG..].try_into().expect("tamanho fixo"),
        );
        let ml_ok = ml_dsa_65::verify(&vk, &composed, purpose.label().as_bytes(), &ml_sig).is_ok();

        if ed_ok && ml_ok {
            Ok(())
        } else {
            Err(CryptoError::Signature)
        }
    }
}

impl std::fmt::Debug for SigningPublicKey {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let fp = self.fingerprint();
        write!(
            f,
            "SigningPublicKey({:02x}{:02x}{:02x}{:02x}…)",
            fp[0], fp[1], fp[2], fp[3]
        )
    }
}

impl CompositeSignature {
    pub fn from_bytes(bytes: &[u8]) -> Result<Self> {
        let arr: [u8; SIGNATURE_SIZE] = bytes
            .try_into()
            .map_err(|_| CryptoError::Format("assinatura com tamanho errado"))?;
        Ok(Self(Box::new(arr)))
    }

    pub fn as_bytes(&self) -> &[u8; SIGNATURE_SIZE] {
        &self.0
    }
}

impl std::fmt::Debug for CompositeSignature {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("CompositeSignature(..)")
    }
}

fn composed_message(purpose: Purpose, public: &SigningPublicKey, message: &[u8]) -> Vec<u8> {
    let label = purpose.label().as_bytes();
    let mut m = Vec::with_capacity(64 + label.len() + message.len());
    m.extend_from_slice(b"omapasswd/v1/sig");
    m.push(label.len() as u8);
    m.extend_from_slice(label);
    m.extend_from_slice(&public.fingerprint());
    m.extend_from_slice(message);
    m
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sign_and_verify() {
        let sk = SigningSecretKey::generate().unwrap();
        let pk = sk.public_key();
        let sig = sk.sign(Purpose::MemberLog, b"registro").unwrap();
        assert!(pk.verify(Purpose::MemberLog, b"registro", &sig).is_ok());
    }

    #[test]
    fn other_message_purpose_or_key_fails() {
        let sk = SigningSecretKey::generate().unwrap();
        let pk = sk.public_key();
        let sig = sk.sign(Purpose::MemberLog, b"registro").unwrap();
        assert!(pk.verify(Purpose::MemberLog, b"outro", &sig).is_err());
        assert!(pk.verify(Purpose::ServerHead, b"registro", &sig).is_err());
        let other = SigningSecretKey::generate().unwrap().public_key();
        assert!(other.verify(Purpose::MemberLog, b"registro", &sig).is_err());
    }

    #[test]
    fn either_half_invalid_rejects() {
        let sk = SigningSecretKey::generate().unwrap();
        let pk = sk.public_key();
        let sig = sk.sign(Purpose::ItemLog, b"m").unwrap();
        for i in [0, ED_SIG - 1, ED_SIG, ED_SIG + 1000, SIGNATURE_SIZE - 1] {
            let mut bytes = *sig.as_bytes();
            bytes[i] ^= 1;
            let bad = CompositeSignature::from_bytes(&bytes).unwrap();
            assert!(pk.verify(Purpose::ItemLog, b"m", &bad).is_err(), "byte {i}");
        }
    }

    #[test]
    fn halves_cannot_be_spliced_across_signatures() {
        // Metade Ed25519 de uma assinatura válida com a metade ML-DSA de outra.
        let sk = SigningSecretKey::generate().unwrap();
        let pk = sk.public_key();
        let a = sk.sign(Purpose::ItemLog, b"a").unwrap();
        let b = sk.sign(Purpose::ItemLog, b"b").unwrap();
        let mut spliced = *a.as_bytes();
        spliced[ED_SIG..].copy_from_slice(&b.as_bytes()[ED_SIG..]);
        let spliced = CompositeSignature::from_bytes(&spliced).unwrap();
        assert!(pk.verify(Purpose::ItemLog, b"a", &spliced).is_err());
        assert!(pk.verify(Purpose::ItemLog, b"b", &spliced).is_err());
    }

    #[test]
    fn public_key_is_deterministic_from_seed() {
        let sk = SigningSecretKey::from_bytes([9; 64]);
        assert_eq!(
            sk.public_key(),
            SigningSecretKey::from_bytes([9; 64]).public_key()
        );
    }
}
