//! Derivação em dois segredos (2SKD), inspirada no 1Password.
//!
//! ```text
//! k_pw        = Argon2id(NFKD(senha), salt, parâmetros)
//! AUK         = HKDF-SHA256(salt = Secret Key, ikm = k_pw, info = "omapasswd/v1/auk" | account_id)
//! auth_secret = HKDF-SHA256(salt = Secret Key, ikm = k_pw, info = "omapasswd/v1/auth" | account_id)
//! ```
//!
//! A AUK embrulha a chave de conta e nunca sai do dispositivo. O `auth_secret`
//! vai ao servidor para autenticar, mas vem de outro ramo do HKDF, então não
//! permite derivar a AUK. A Secret Key (128 bits) no meio torna inviável o
//! ataque offline à senha mesmo com o banco do servidor vazado.

use argon2::{Algorithm, Argon2, Params, Version};
use hkdf::Hkdf;
use secrecy::{ExposeSecret, SecretString};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use unicode_normalization::UnicodeNormalization;
use zeroize::{Zeroize, ZeroizeOnDrop, Zeroizing};

use super::purpose::DOMAIN;
use super::{CryptoError, Result, SymmetricKey, random_array};

/// Parâmetros do Argon2id de uma conta.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct KdfParams {
    pub memory_kib: u32,
    pub iterations: u32,
    pub parallelism: u32,
}

impl KdfParams {
    /// Padrão para contas novas: 128 MiB, 3 passadas, 4 vias.
    pub const DEFAULT: KdfParams = KdfParams {
        memory_kib: 128 * 1024,
        iterations: 3,
        parallelism: 4,
    };
    /// Piso abaixo do qual o cliente recusa derivar (proteção contra rebaixamento).
    pub const FLOOR: KdfParams = KdfParams {
        memory_kib: 64 * 1024,
        iterations: 2,
        parallelism: 1,
    };
    /// Teto, para que um servidor malicioso não trave o cliente com parâmetros absurdos.
    pub const CEILING: KdfParams = KdfParams {
        memory_kib: 4 * 1024 * 1024,
        iterations: 64,
        parallelism: 64,
    };

    /// Recusa parâmetros abaixo do piso ou acima do teto.
    pub fn check(&self) -> Result<()> {
        let f = Self::FLOOR;
        let c = Self::CEILING;
        if self.memory_kib < f.memory_kib
            || self.iterations < f.iterations
            || self.parallelism < f.parallelism
        {
            return Err(CryptoError::WeakParameters);
        }
        if self.memory_kib > c.memory_kib
            || self.iterations > c.iterations
            || self.parallelism > c.parallelism
        {
            return Err(CryptoError::Input(
                "parâmetros de derivação acima do máximo",
            ));
        }
        Ok(())
    }

    /// Se a conta deve ser endurecida para o padrão atual no próximo desbloqueio.
    pub fn below_default(&self) -> bool {
        self.memory_kib < Self::DEFAULT.memory_kib || self.iterations < Self::DEFAULT.iterations
    }
}

/// Salt do Argon2id de uma conta (16 bytes aleatórios, guardado no servidor).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct KdfSalt(pub [u8; 16]);

impl KdfSalt {
    pub fn generate() -> Result<Self> {
        Ok(Self(random_array()?))
    }
}

/// Segredo de autenticação enviado ao servidor no login.
#[derive(Clone, Zeroize, ZeroizeOnDrop, PartialEq, Eq)]
pub struct AuthSecret([u8; 32]);

impl AuthSecret {
    pub fn expose(&self) -> &[u8; 32] {
        &self.0
    }
}

impl std::fmt::Debug for AuthSecret {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("AuthSecret(<oculto>)")
    }
}

/// Resultado da derivação a partir da senha mestra e da Secret Key.
pub struct DerivedKeys {
    /// Chave de destravamento da conta (embrulha a chave de conta).
    pub auk: SymmetricKey,
    /// Credencial de login no servidor.
    pub auth: AuthSecret,
}

/// Deriva AUK e `auth_secret`. A senha é normalizada em NFKD, para que a mesma
/// senha digitada em teclados diferentes produza os mesmos bytes.
pub fn derive(
    password: &SecretString,
    secret_key: &SecretKey,
    salt: &KdfSalt,
    params: &KdfParams,
    account_id: &[u8],
) -> Result<DerivedKeys> {
    params.check()?;
    let password = password.expose_secret();
    if password.is_empty() {
        return Err(CryptoError::Input("senha vazia"));
    }
    let normalized = Zeroizing::new(password.nfkd().collect::<String>());
    let argon_params = Params::new(
        params.memory_kib,
        params.iterations,
        params.parallelism,
        Some(32),
    )
    .map_err(|_| CryptoError::Input("parâmetros de derivação inválidos"))?;
    let argon = Argon2::new(Algorithm::Argon2id, Version::V0x13, argon_params);
    let mut k_pw = Zeroizing::new([0u8; 32]);
    argon
        .hash_password_into(normalized.as_bytes(), &salt.0, k_pw.as_mut())
        .map_err(|_| CryptoError::Input("falha no Argon2id"))?;

    let hk = Hkdf::<Sha256>::new(Some(secret_key.expose()), k_pw.as_ref());
    let mut auk = [0u8; 32];
    let mut auth = [0u8; 32];
    hk.expand_multi_info(&[format!("{DOMAIN}auk").as_bytes(), account_id], &mut auk)
        .map_err(|_| CryptoError::Format("hkdf"))?;
    hk.expand_multi_info(&[format!("{DOMAIN}auth").as_bytes(), account_id], &mut auth)
        .map_err(|_| CryptoError::Format("hkdf"))?;
    let keys = DerivedKeys {
        auk: SymmetricKey::from_bytes(auk),
        auth: AuthSecret(auth),
    };
    auk.zeroize();
    auth.zeroize();
    Ok(keys)
}

/// Prefixo legível da Secret Key, que identifica o formato.
pub const SECRET_KEY_PREFIX: &str = "OP1";
const CROCKFORD: &[u8; 32] = b"0123456789ABCDEFGHJKMNPQRSTVWXYZ";

/// A Secret Key: 128 bits aleatórios gerados no dispositivo, nunca enviados ao
/// servidor. Apresentada como `OP1-XXXXX-XXXXX-XXXXX-XXXXX-XXXXX-XXX`, em
/// Base32 de Crockford (sem I, L, O, U) com 2 caracteres de verificação.
#[derive(Clone, Zeroize, ZeroizeOnDrop, PartialEq, Eq)]
pub struct SecretKey([u8; 16]);

impl SecretKey {
    pub fn generate() -> Result<Self> {
        Ok(Self(random_array()?))
    }

    pub fn from_bytes(bytes: [u8; 16]) -> Self {
        Self(bytes)
    }

    pub fn expose(&self) -> &[u8; 16] {
        &self.0
    }

    /// Formato de exibição, com grupos separados por hífen.
    pub fn to_display(&self) -> Zeroizing<String> {
        let mut chars = encode_base32(&self.0);
        chars.extend_from_slice(&checksum(&self.0));
        let mut out = String::from(SECRET_KEY_PREFIX);
        for chunk in chars.chunks(5) {
            out.push('-');
            out.extend(chunk.iter().map(|&c| c as char));
        }
        chars.zeroize();
        Zeroizing::new(out)
    }

    /// Lê a Secret Key digitada: ignora caixa, espaços e hífens, e aceita as
    /// trocas comuns de Crockford (O por 0, I e L por 1).
    pub fn parse(text: &str) -> Result<Self> {
        let cleaned: Zeroizing<String> = Zeroizing::new(
            text.chars()
                .filter(|c| !c.is_whitespace() && *c != '-')
                .collect::<String>()
                .to_ascii_uppercase(),
        );
        let body = cleaned
            .strip_prefix(SECRET_KEY_PREFIX)
            .ok_or(CryptoError::Input("Secret Key sem o prefixo OP1"))?;
        if body.len() != 28 {
            return Err(CryptoError::Input("Secret Key com tamanho errado"));
        }
        let mut values = Zeroizing::new(Vec::with_capacity(28));
        for c in body.bytes() {
            let c = match c {
                b'O' => b'0',
                b'I' | b'L' => b'1',
                other => other,
            };
            let v = CROCKFORD
                .iter()
                .position(|&x| x == c)
                .ok_or(CryptoError::Input("caractere inválido na Secret Key"))?;
            values.push(v as u8);
        }
        let bytes =
            decode_base32(&values[..26]).ok_or(CryptoError::Input("Secret Key inválida"))?;
        let expected = checksum(&bytes);
        let given = [
            CROCKFORD[values[26] as usize],
            CROCKFORD[values[27] as usize],
        ];
        if expected != given {
            return Err(CryptoError::Input("Secret Key digitada com erro"));
        }
        Ok(Self(bytes))
    }
}

impl std::fmt::Debug for SecretKey {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("SecretKey(<oculta>)")
    }
}

fn encode_base32(bytes: &[u8; 16]) -> Vec<u8> {
    // 128 bits em 26 símbolos de 5 bits; o último carrega 3 bits e 2 zeros.
    let mut out = Vec::with_capacity(26);
    let mut acc: u32 = 0;
    let mut bits = 0;
    for &b in bytes {
        acc = (acc << 8) | b as u32;
        bits += 8;
        while bits >= 5 {
            bits -= 5;
            out.push(CROCKFORD[((acc >> bits) & 31) as usize]);
        }
    }
    if bits > 0 {
        out.push(CROCKFORD[((acc << (5 - bits)) & 31) as usize]);
    }
    out
}

fn decode_base32(values: &[u8]) -> Option<[u8; 16]> {
    let mut out = [0u8; 16];
    let mut acc: u32 = 0;
    let mut bits = 0;
    let mut i = 0;
    for &v in values {
        acc = (acc << 5) | v as u32;
        bits += 5;
        if bits >= 8 {
            bits -= 8;
            out[i] = (acc >> bits) as u8;
            i += 1;
        }
    }
    // Os 2 bits que sobram no último símbolo precisam ser zero.
    (i == 16 && acc & ((1 << bits) - 1) == 0).then_some(out)
}

fn checksum(bytes: &[u8; 16]) -> [u8; 2] {
    let digest = Sha256::digest([b"omapasswd/v1/secret-key".as_slice(), bytes].concat());
    let v = u16::from_be_bytes([digest[0], digest[1]]) >> 6;
    [
        CROCKFORD[(v >> 5) as usize & 31],
        CROCKFORD[v as usize & 31],
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pw(s: &str) -> SecretString {
        SecretString::from(s)
    }

    fn fixed() -> (SecretKey, KdfSalt) {
        (SecretKey::from_bytes([0x11; 16]), KdfSalt([0x22; 16]))
    }

    #[test]
    fn derivation_is_deterministic_and_pinned() {
        let (sk, salt) = fixed();
        let a = derive(
            &pw("correct horse"),
            &sk,
            &salt,
            &KdfParams::FLOOR,
            b"acct-1",
        )
        .unwrap();
        let b = derive(
            &pw("correct horse"),
            &sk,
            &salt,
            &KdfParams::FLOOR,
            b"acct-1",
        )
        .unwrap();
        assert_eq!(a.auk, b.auk);
        assert_eq!(a.auth, b.auth);
        // Vetor fixo: mudar a derivação quebra contas existentes.
        assert_eq!(hex::encode(a.auk.expose()), PINNED_AUK);
        assert_eq!(hex::encode(a.auth.expose()), PINNED_AUTH);
    }

    // Gerados por esta implementação e fixados como regressão.
    const PINNED_AUK: &str = "c2f99ec37d8de8fb4ddf0bccd1e7c429963c201083995da476cb396436c96140";
    const PINNED_AUTH: &str = "358eb799db16ee5d0900ce6a61c01c141f2f0827565a9141a7611be27f763190";

    #[test]
    fn auk_and_auth_are_independent() {
        let (sk, salt) = fixed();
        let k = derive(
            &pw("correct horse"),
            &sk,
            &salt,
            &KdfParams::FLOOR,
            b"acct-1",
        )
        .unwrap();
        assert_ne!(k.auk.expose(), k.auth.expose());
    }

    #[test]
    fn every_input_matters() {
        let (sk, salt) = fixed();
        let base = derive(&pw("pw"), &sk, &salt, &KdfParams::FLOOR, b"a").unwrap();
        let other_sk = derive(
            &pw("pw"),
            &SecretKey::from_bytes([0x12; 16]),
            &salt,
            &KdfParams::FLOOR,
            b"a",
        )
        .unwrap();
        let other_salt = derive(
            &pw("pw"),
            &sk,
            &KdfSalt([0x23; 16]),
            &KdfParams::FLOOR,
            b"a",
        )
        .unwrap();
        let other_pw = derive(&pw("pW"), &sk, &salt, &KdfParams::FLOOR, b"a").unwrap();
        let other_acct = derive(&pw("pw"), &sk, &salt, &KdfParams::FLOOR, b"b").unwrap();
        for k in [&other_sk, &other_salt, &other_pw, &other_acct] {
            assert_ne!(k.auk, base.auk);
            assert_ne!(k.auth, base.auth);
        }
    }

    #[test]
    fn password_is_unicode_normalized() {
        let (sk, salt) = fixed();
        // "é" pré-composto (U+00E9) e "e" + acento combinante (U+0301).
        let a = derive(&pw("caf\u{e9}"), &sk, &salt, &KdfParams::FLOOR, b"a").unwrap();
        let b = derive(&pw("cafe\u{301}"), &sk, &salt, &KdfParams::FLOOR, b"a").unwrap();
        assert_eq!(a.auk, b.auk);
    }

    #[test]
    fn weak_parameters_are_refused() {
        let (sk, salt) = fixed();
        let weak = KdfParams {
            memory_kib: 8 * 1024,
            iterations: 1,
            parallelism: 1,
        };
        assert_eq!(
            derive(&pw("pw"), &sk, &salt, &weak, b"a").err(),
            Some(CryptoError::WeakParameters)
        );
        let absurd = KdfParams {
            memory_kib: u32::MAX,
            iterations: 3,
            parallelism: 4,
        };
        assert!(derive(&pw("pw"), &sk, &salt, &absurd, b"a").is_err());
        assert!(KdfParams::FLOOR.check().is_ok());
        assert!(KdfParams::DEFAULT.check().is_ok());
        assert!(KdfParams::FLOOR.below_default());
        assert!(!KdfParams::DEFAULT.below_default());
    }

    #[test]
    fn empty_password_is_refused() {
        let (sk, salt) = fixed();
        assert!(derive(&pw(""), &sk, &salt, &KdfParams::FLOOR, b"a").is_err());
    }

    #[test]
    fn secret_key_display_round_trips() {
        for _ in 0..200 {
            let sk = SecretKey::generate().unwrap();
            let shown = sk.to_display();
            assert!(shown.starts_with("OP1-"));
            assert_eq!(shown.len(), 3 + 6 + 28);
            assert_eq!(SecretKey::parse(&shown).unwrap(), sk);
        }
    }

    #[test]
    fn secret_key_parse_is_forgiving_but_checked() {
        let sk = SecretKey::from_bytes([0xA5; 16]);
        let shown = sk.to_display().to_string();
        let body = shown.strip_prefix("OP1").unwrap();
        let sloppy = format!(
            "op1{}",
            body.to_lowercase()
                .replace('-', " ")
                .replace('0', "o")
                .replace('1', "l")
        );
        assert_eq!(SecretKey::parse(&sloppy).unwrap(), sk);
        // Trocar um caractere é detectado pela verificação.
        let mut chars: Vec<char> = shown.chars().collect();
        let i = 6;
        chars[i] = if chars[i] == 'A' { 'B' } else { 'A' };
        let typo: String = chars.into_iter().collect();
        assert!(SecretKey::parse(&typo).is_err());
        assert!(SecretKey::parse("XYZ-123").is_err());
    }
}
