//! X-Wing: KEM híbrido X25519 + ML-KEM-768 (draft-connolly-cfrg-xwing-kem).
//!
//! Montado sobre o ML-KEM-768 do libcrux (formalmente verificado) e o X25519
//! do curve25519-dalek, seguindo o draft:
//!
//! ```text
//! expandido     = SHAKE256(sk, 96)
//! (pk_M, sk_M)  = ML-KEM-768.KeyGen_internal(expandido[0..32], expandido[32..64])
//! sk_X          = expandido[64..96];  pk_X = X25519(sk_X, base)
//! pk            = pk_M || pk_X                                     (1216 bytes)
//!
//! Encaps(pk, eseed[64]):
//!   (ss_M, ct_M) = ML-KEM-768.Encaps(pk_M, eseed[0..32])
//!   ek_X = eseed[32..64];  ct_X = X25519(ek_X, base);  ss_X = X25519(ek_X, pk_X)
//!   ss = SHA3-256(ss_M || ss_X || ct_X || pk_X || "\.//^\")
//!   ct = ct_M || ct_X                                               (1120 bytes)
//! ```
//!
//! A segurança vale enquanto qualquer um dos dois componentes resistir: um
//! defeito no ML-KEM, que é recente, não deixa a troca de chaves pior que o
//! X25519 clássico, e um computador quântico que quebre o X25519 ainda esbarra
//! no ML-KEM.

use libcrux_ml_kem::mlkem768;
use sha3::{Digest, Sha3_256};
use shake::{ExtendableOutput, Shake256, Update, XofReader};
use x25519_dalek::{PublicKey, StaticSecret};
use zeroize::{Zeroize, ZeroizeOnDrop, Zeroizing};

use super::{CryptoError, Result, random_array};

pub const SECRET_KEY_SIZE: usize = 32;
pub const PUBLIC_KEY_SIZE: usize = 1216;
pub const CIPHERTEXT_SIZE: usize = 1120;
pub const SHARED_SECRET_SIZE: usize = 32;
const MLKEM_PK: usize = 1184;
const MLKEM_CT: usize = 1088;
const LABEL: &[u8; 6] = br"\.//^\";

/// Chave secreta X-Wing: a semente de 32 bytes da qual tudo é expandido.
#[derive(Clone, Zeroize, ZeroizeOnDrop)]
pub struct XWingSecretKey([u8; SECRET_KEY_SIZE]);

/// Chave pública X-Wing (`pk_M || pk_X`).
#[derive(Clone, PartialEq, Eq)]
pub struct XWingPublicKey(Box<[u8; PUBLIC_KEY_SIZE]>);

/// Texto cifrado X-Wing (`ct_M || ct_X`).
#[derive(Clone, PartialEq, Eq)]
pub struct XWingCiphertext(Box<[u8; CIPHERTEXT_SIZE]>);

/// Segredo compartilhado de 32 bytes.
#[derive(Zeroize, ZeroizeOnDrop, PartialEq, Eq)]
pub struct SharedSecret([u8; SHARED_SECRET_SIZE]);

impl SharedSecret {
    pub fn expose(&self) -> &[u8; SHARED_SECRET_SIZE] {
        &self.0
    }
}

impl std::fmt::Debug for SharedSecret {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("SharedSecret(<oculto>)")
    }
}

struct Expanded {
    mlkem: mlkem768::MlKem768KeyPair,
    x_secret: StaticSecret,
    x_public: PublicKey,
}

impl XWingSecretKey {
    pub fn generate() -> Result<Self> {
        Ok(Self(random_array()?))
    }

    pub fn from_bytes(bytes: [u8; SECRET_KEY_SIZE]) -> Self {
        Self(bytes)
    }

    pub fn expose(&self) -> &[u8; SECRET_KEY_SIZE] {
        &self.0
    }

    fn expand(&self) -> Expanded {
        let mut shaker = Shake256::default();
        shaker.update(&self.0);
        let mut reader = shaker.finalize_xof();
        let mut seed = Zeroizing::new([0u8; 64]);
        reader.read(seed.as_mut());
        let mut sk_x = Zeroizing::new([0u8; 32]);
        reader.read(sk_x.as_mut());
        let mlkem = mlkem768::generate_key_pair(*seed);
        let x_secret = StaticSecret::from(*sk_x);
        let x_public = PublicKey::from(&x_secret);
        Expanded {
            mlkem,
            x_secret,
            x_public,
        }
    }

    pub fn public_key(&self) -> XWingPublicKey {
        let e = self.expand();
        let mut pk = Box::new([0u8; PUBLIC_KEY_SIZE]);
        pk[..MLKEM_PK].copy_from_slice(e.mlkem.public_key().as_slice());
        pk[MLKEM_PK..].copy_from_slice(e.x_public.as_bytes());
        XWingPublicKey(pk)
    }

    /// Recupera o segredo compartilhado. Como no ML-KEM, um texto cifrado
    /// adulterado produz um segredo diferente (rejeição implícita), que depois
    /// faz falhar a AEAD que o usa.
    pub fn decapsulate(&self, ct: &XWingCiphertext) -> SharedSecret {
        let e = self.expand();
        let ct_m: [u8; MLKEM_CT] = ct.0[..MLKEM_CT].try_into().expect("tamanho fixo");
        let ct_x: [u8; 32] = ct.0[MLKEM_CT..].try_into().expect("tamanho fixo");
        let ss_m = mlkem768::decapsulate(
            e.mlkem.private_key(),
            &mlkem768::MlKem768Ciphertext::from(ct_m),
        );
        let ct_x = PublicKey::from(ct_x);
        let ss_x = e.x_secret.diffie_hellman(&ct_x);
        combiner(
            &ss_m,
            ss_x.as_bytes(),
            ct_x.as_bytes(),
            e.x_public.as_bytes(),
        )
    }
}

impl std::fmt::Debug for XWingSecretKey {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("XWingSecretKey(<oculta>)")
    }
}

impl XWingPublicKey {
    pub fn from_bytes(bytes: &[u8]) -> Result<Self> {
        let arr: [u8; PUBLIC_KEY_SIZE] = bytes
            .try_into()
            .map_err(|_| CryptoError::Format("chave pública X-Wing com tamanho errado"))?;
        let pk_m: [u8; MLKEM_PK] = arr[..MLKEM_PK].try_into().expect("tamanho fixo");
        if !mlkem768::validate_public_key(&mlkem768::MlKem768PublicKey::from(pk_m)) {
            return Err(CryptoError::Format("chave pública ML-KEM inválida"));
        }
        Ok(Self(Box::new(arr)))
    }

    pub fn as_bytes(&self) -> &[u8; PUBLIC_KEY_SIZE] {
        &self.0
    }

    /// Encapsula um segredo novo para esta chave.
    pub fn encapsulate(&self) -> Result<(XWingCiphertext, SharedSecret)> {
        let eseed: Zeroizing<[u8; 64]> = Zeroizing::new(random_array()?);
        Ok(self.encapsulate_deterministic(&eseed))
    }

    /// Encapsulamento com a aleatoriedade explícita (usado pelos vetores de teste).
    pub fn encapsulate_deterministic(&self, eseed: &[u8; 64]) -> (XWingCiphertext, SharedSecret) {
        let pk_m: [u8; MLKEM_PK] = self.0[..MLKEM_PK].try_into().expect("tamanho fixo");
        let pk_x: [u8; 32] = self.0[MLKEM_PK..].try_into().expect("tamanho fixo");
        let rand_m: [u8; 32] = eseed[..32].try_into().expect("tamanho fixo");
        let rand_x: [u8; 32] = eseed[32..].try_into().expect("tamanho fixo");

        let (ct_m, ss_m) = mlkem768::encapsulate(&mlkem768::MlKem768PublicKey::from(pk_m), rand_m);
        let ek_x = StaticSecret::from(rand_x);
        let ct_x = PublicKey::from(&ek_x);
        let pk_x = PublicKey::from(pk_x);
        let ss_x = ek_x.diffie_hellman(&pk_x);
        let ss = combiner(&ss_m, ss_x.as_bytes(), ct_x.as_bytes(), pk_x.as_bytes());

        let mut ct = Box::new([0u8; CIPHERTEXT_SIZE]);
        ct[..MLKEM_CT].copy_from_slice(ct_m.as_slice());
        ct[MLKEM_CT..].copy_from_slice(ct_x.as_bytes());
        (XWingCiphertext(ct), ss)
    }
}

impl std::fmt::Debug for XWingPublicKey {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "XWingPublicKey({}…)", hex_prefix(&self.0[MLKEM_PK..]))
    }
}

impl XWingCiphertext {
    pub fn from_bytes(bytes: &[u8]) -> Result<Self> {
        let arr: [u8; CIPHERTEXT_SIZE] = bytes
            .try_into()
            .map_err(|_| CryptoError::Format("texto cifrado X-Wing com tamanho errado"))?;
        Ok(Self(Box::new(arr)))
    }

    pub fn as_bytes(&self) -> &[u8; CIPHERTEXT_SIZE] {
        &self.0
    }
}

impl std::fmt::Debug for XWingCiphertext {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("XWingCiphertext(..)")
    }
}

fn combiner(ss_m: &[u8], ss_x: &[u8; 32], ct_x: &[u8; 32], pk_x: &[u8; 32]) -> SharedSecret {
    let mut h = Sha3_256::new();
    Digest::update(&mut h, ss_m);
    Digest::update(&mut h, ss_x);
    Digest::update(&mut h, ct_x);
    Digest::update(&mut h, pk_x);
    Digest::update(&mut h, LABEL);
    SharedSecret(h.finalize().into())
}

fn hex_prefix(bytes: &[u8]) -> String {
    bytes.iter().take(4).map(|b| format!("{b:02x}")).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip() {
        let sk = XWingSecretKey::generate().unwrap();
        let pk = sk.public_key();
        let (ct, ss) = pk.encapsulate().unwrap();
        assert_eq!(sk.decapsulate(&ct), ss);
    }

    #[test]
    fn wrong_key_or_tampered_ciphertext_gives_other_secret() {
        let sk = XWingSecretKey::generate().unwrap();
        let other = XWingSecretKey::generate().unwrap();
        let (ct, ss) = sk.public_key().encapsulate().unwrap();
        assert!(other.decapsulate(&ct) != ss);
        for i in [0, 500, MLKEM_CT - 1, MLKEM_CT, CIPHERTEXT_SIZE - 1] {
            let mut bytes = *ct.as_bytes();
            bytes[i] ^= 1;
            let tampered = XWingCiphertext::from_bytes(&bytes).unwrap();
            assert!(sk.decapsulate(&tampered) != ss, "byte {i}");
        }
    }

    #[test]
    fn rejects_malformed_inputs() {
        assert!(XWingPublicKey::from_bytes(&[0u8; 10]).is_err());
        assert!(XWingCiphertext::from_bytes(&[0u8; 10]).is_err());
        // Coeficientes fora do intervalo (0xFF..) tornam a chave ML-KEM inválida.
        assert!(XWingPublicKey::from_bytes(&[0xFF; PUBLIC_KEY_SIZE]).is_err());
    }
}
