//! Provedor de passkeys: cria credenciais WebAuthn de sites e assina as
//! asserções com a chave guardada num item Passkey do cofre.
//!
//! - Chaves P-256 (ES256) ou Ed25519, geradas no dispositivo.
//! - `authenticatorData` com UP, BE e BS (credencial sincronizável), contador
//!   sempre 0 (o mesmo valor em todos os dispositivos que sincronizam a
//!   passkey) e o AAGUID do omapasswd.
//! - Atestação `none`.
//! - UV só quando o cofre foi destravado por completo (senha, chave FIDO2 ou
//!   autenticação do sistema) há menos de 5 minutos.

use ed25519_dalek::Signer as _;
use p256::ecdsa::signature::Signer as _;
use p256::pkcs8::{DecodePrivateKey, EncodePrivateKey, EncodePublicKey};
use sha2::{Digest, Sha256};

use super::item::{Passkey, PasskeyAlgorithm};
use crate::crypto::fido::{attestation_object_none, cbor};
use crate::crypto::random_array;

/// AAGUID do omapasswd (aleatório, fixo), para os sites reconhecerem o provedor.
pub const AAGUID: [u8; 16] =
    [0x6f, 0x6d, 0x61, 0x70, 0x61, 0x73, 0x73, 0x77, 0x64, 0x2d, 0x70, 0x6b, 0x2d, 0x76, 0x31, 0x00];
pub const COSE_ES256: i64 = -7;
pub const COSE_EDDSA: i64 = -8;
/// Janela em que o desbloqueio completo ainda vale como verificação do usuário.
pub const UV_WINDOW_MS: i64 = 5 * 60 * 1000;

const UP: u8 = 0x01;
const UV: u8 = 0x04;
const BE: u8 = 0x08;
const BS: u8 = 0x10;
const AT: u8 = 0x40;

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum PasskeyError {
    #[error("nenhum algoritmo suportado (o omapasswd usa ES256 e Ed25519)")]
    NoAlgorithm,
    #[error("chave da passkey inválida")]
    Key,
    #[error("aleatoriedade do sistema indisponível")]
    Random,
}

/// A verificação do usuário vale agora?
pub fn uv_allowed(full_unlock_at: i64, now: i64) -> bool {
    full_unlock_at > 0 && now >= full_unlock_at && now - full_unlock_at < UV_WINDOW_MS
}

/// O que o site recebe no cadastro.
#[derive(Debug, Clone)]
pub struct Registration {
    pub credential_id: Vec<u8>,
    pub auth_data: Vec<u8>,
    pub attestation_object: Vec<u8>,
    /// SubjectPublicKeyInfo em DER (`getPublicKey()`).
    pub public_key_der: Vec<u8>,
    pub algorithm: i64,
}

/// O que o site recebe no login.
#[derive(Debug, Clone)]
pub struct Assertion {
    pub credential_id: Vec<u8>,
    pub auth_data: Vec<u8>,
    pub signature: Vec<u8>,
    pub user_handle: Vec<u8>,
}

pub struct NewPasskey<'a> {
    pub rp_id: &'a str,
    pub user_handle: &'a [u8],
    pub user_name: &'a str,
    pub user_display_name: &'a str,
    /// `pubKeyCredParams` do site, em ordem de preferência.
    pub algorithms: &'a [i64],
    pub client_data_hash: &'a [u8; 32],
    pub uv: bool,
}

fn flags(uv: bool) -> u8 {
    UP | BE | BS | if uv { UV } else { 0 }
}

fn auth_data(rp_id: &str, flags: u8, attested: Option<(&[u8], &[u8])>) -> Vec<u8> {
    let mut out = Sha256::digest(rp_id.as_bytes()).to_vec();
    out.push(flags | if attested.is_some() { AT } else { 0 });
    out.extend(0u32.to_be_bytes());
    if let Some((id, cose)) = attested {
        out.extend(AAGUID);
        out.extend((id.len() as u16).to_be_bytes());
        out.extend_from_slice(id);
        out.extend_from_slice(cose);
    }
    out
}

/// Cria a credencial e o item Passkey que a guarda.
pub fn create(req: &NewPasskey) -> Result<(Passkey, Registration), PasskeyError> {
    let algorithm = req
        .algorithms
        .iter()
        .copied()
        .find(|a| *a == COSE_ES256 || *a == COSE_EDDSA)
        .ok_or(PasskeyError::NoAlgorithm)?;
    let credential_id = random_array::<32>().map_err(|_| PasskeyError::Random)?.to_vec();
    let seed = zeroize::Zeroizing::new(random_array::<32>().map_err(|_| PasskeyError::Random)?);
    let mut cose = Vec::new();
    let (private_key, public_key_der, alg) = if algorithm == COSE_ES256 {
        let key = p256::ecdsa::SigningKey::from_bytes(&(*seed).into()).map_err(|_| PasskeyError::Key)?;
        let point = key.verifying_key().to_encoded_point(false);
        cbor::map(&mut cose, 5);
        for (k, v) in [(1, 2), (3, COSE_ES256), (-1, 1)] {
            cbor::int(&mut cose, k);
            cbor::int(&mut cose, v);
        }
        cbor::int(&mut cose, -2);
        cbor::bytes(&mut cose, point.x().ok_or(PasskeyError::Key)?);
        cbor::int(&mut cose, -3);
        cbor::bytes(&mut cose, point.y().ok_or(PasskeyError::Key)?);
        let pkcs8 = key.to_pkcs8_der().map_err(|_| PasskeyError::Key)?;
        let spki = key.verifying_key().to_public_key_der().map_err(|_| PasskeyError::Key)?;
        (pkcs8.as_bytes().to_vec(), spki.as_bytes().to_vec(), PasskeyAlgorithm::Es256)
    } else {
        let key = ed25519_dalek::SigningKey::from_bytes(&seed);
        let public = key.verifying_key().to_bytes();
        cbor::map(&mut cose, 4);
        for (k, v) in [(1, 1), (3, COSE_EDDSA), (-1, 6)] {
            cbor::int(&mut cose, k);
            cbor::int(&mut cose, v);
        }
        cbor::int(&mut cose, -2);
        cbor::bytes(&mut cose, &public);
        // SPKI de Ed25519: prefixo fixo da RFC 8410 + a chave.
        let mut spki = vec![0x30, 0x2a, 0x30, 0x05, 0x06, 0x03, 0x2b, 0x65, 0x70, 0x03, 0x21, 0x00];
        spki.extend(public);
        (seed.to_vec(), spki, PasskeyAlgorithm::Ed25519)
    };
    let data = auth_data(req.rp_id, flags(req.uv), Some((&credential_id, &cose)));
    let b64 = omapasswd_proto::b64::encode;
    let item = Passkey {
        rp_id: req.rp_id.to_owned(),
        user_name: req.user_name.to_owned(),
        user_display_name: req.user_display_name.to_owned(),
        user_handle: b64(req.user_handle),
        credential_id: b64(&credential_id),
        algorithm: alg,
        private_key: b64(&private_key),
    };
    let reg = Registration {
        attestation_object: attestation_object_none(&data),
        credential_id,
        auth_data: data,
        public_key_der,
        algorithm,
    };
    Ok((item, reg))
}

/// Assina um desafio com a passkey.
pub fn assert(passkey: &Passkey, client_data_hash: &[u8; 32], uv: bool) -> Result<Assertion, PasskeyError> {
    let decode = |s: &str| omapasswd_proto::b64::decode(s).map_err(|_| PasskeyError::Key);
    let private = zeroize::Zeroizing::new(decode(&passkey.private_key)?);
    let data = auth_data(&passkey.rp_id, flags(uv), None);
    let mut msg = data.clone();
    msg.extend_from_slice(client_data_hash);
    let signature = match passkey.algorithm {
        PasskeyAlgorithm::Es256 => {
            let key = p256::ecdsa::SigningKey::from_pkcs8_der(&private).map_err(|_| PasskeyError::Key)?;
            let sig: p256::ecdsa::Signature = key.sign(&msg);
            sig.to_der().as_bytes().to_vec()
        }
        PasskeyAlgorithm::Ed25519 => {
            let seed: [u8; 32] = private.as_slice().try_into().map_err(|_| PasskeyError::Key)?;
            ed25519_dalek::SigningKey::from_bytes(&seed).sign(&msg).to_bytes().to_vec()
        }
    };
    Ok(Assertion {
        credential_id: decode(&passkey.credential_id)?,
        auth_data: data,
        signature,
        user_handle: decode(&passkey.user_handle)?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use webauthn_rs::prelude::*;

    const ORIGIN: &str = "https://exemplo.com";

    fn client_data(kind: &str, challenge: &str) -> Vec<u8> {
        crate::crypto::fido::client_data_json(kind, challenge, ORIGIN)
    }

    fn hash(b: &[u8]) -> [u8; 32] {
        Sha256::digest(b).into()
    }

    /// O site (webauthn-rs) aceita o cadastro e o login feitos pelo omapasswd.
    #[test]
    fn a_relying_party_accepts_registration_and_login() {
        let wa = WebauthnBuilder::new("exemplo.com", &Url::parse(ORIGIN).unwrap()).unwrap().build().unwrap();
        let user = Uuid::from_bytes([7; 16]);
        let (ccr, reg_state) = wa.start_passkey_registration(user, "ana", "Ana", None).unwrap();
        let options = serde_json::to_value(&ccr).unwrap();
        let challenge = options["publicKey"]["challenge"].as_str().unwrap();
        let cd = client_data("webauthn.create", challenge);
        let user_handle = omapasswd_proto::b64::decode(options["publicKey"]["user"]["id"].as_str().unwrap()).unwrap();
        let (item, reg) = create(&NewPasskey {
            rp_id: "exemplo.com",
            user_handle: &user_handle,
            user_name: "ana",
            user_display_name: "Ana",
            algorithms: &[COSE_ES256, COSE_EDDSA],
            client_data_hash: &hash(&cd),
            uv: true,
        })
        .unwrap();
        assert_eq!(reg.algorithm, COSE_ES256);
        assert_eq!(item.algorithm, PasskeyAlgorithm::Es256);
        // UP, UV, BE, BS e AT; contador 0; AAGUID próprio.
        assert_eq!(reg.auth_data[32], UP | UV | BE | BS | AT);
        assert_eq!(&reg.auth_data[33..37], &[0, 0, 0, 0]);
        assert_eq!(&reg.auth_data[37..53], &AAGUID);
        let b64 = omapasswd_proto::b64::encode;
        let id = b64(&reg.credential_id);
        let rpk: RegisterPublicKeyCredential = serde_json::from_value(serde_json::json!({
            "id": id, "rawId": id, "type": "public-key", "extensions": {},
            "response": { "attestationObject": b64(&reg.attestation_object), "clientDataJSON": b64(&cd) },
        }))
        .unwrap();
        let passkey = wa.finish_passkey_registration(&rpk, &reg_state).unwrap();
        let cred_id: &[u8] = passkey.cred_id().as_ref();
        assert_eq!(cred_id, reg.credential_id.as_slice());

        let (rcr, auth_state) = wa.start_passkey_authentication(&[passkey]).unwrap();
        let options = serde_json::to_value(&rcr).unwrap();
        let cd = client_data("webauthn.get", options["publicKey"]["challenge"].as_str().unwrap());
        let a = assert(&item, &hash(&cd), true).unwrap();
        let pkc: PublicKeyCredential = serde_json::from_value(serde_json::json!({
            "id": id, "rawId": id, "type": "public-key", "extensions": {},
            "response": { "authenticatorData": b64(&a.auth_data), "clientDataJSON": b64(&cd),
                          "signature": b64(&a.signature), "userHandle": b64(&a.user_handle) },
        }))
        .unwrap();
        let result = wa.finish_passkey_authentication(&pkc, &auth_state).unwrap();
        assert!(result.user_verified());
        assert!(result.backup_eligible() && result.backup_state());
        assert_eq!(result.counter(), 0);
    }

    #[test]
    fn site_that_only_accepts_es256_gets_p256_and_ed25519_signs_too() {
        let cdh = [3u8; 32];
        let req = |algs: &'static [i64]| NewPasskey {
            rp_id: "exemplo.com",
            user_handle: b"u",
            user_name: "ana",
            user_display_name: "",
            algorithms: algs,
            client_data_hash: &cdh,
            uv: false,
        };
        let (item, _) = create(&req(&[COSE_ES256])).unwrap();
        assert_eq!(item.algorithm, PasskeyAlgorithm::Es256);
        assert_eq!(create(&req(&[-257])).unwrap_err(), PasskeyError::NoAlgorithm);

        let (ed, reg) = create(&req(&[COSE_EDDSA, COSE_ES256])).unwrap();
        assert_eq!(ed.algorithm, PasskeyAlgorithm::Ed25519);
        assert_eq!(reg.auth_data[32], UP | BE | BS | AT, "sem UV");
        let a = assert(&ed, &cdh, false).unwrap();
        let public: [u8; 32] = reg.public_key_der[12..].try_into().unwrap();
        let vk = ed25519_dalek::VerifyingKey::from_bytes(&public).unwrap();
        let mut msg = a.auth_data.clone();
        msg.extend_from_slice(&cdh);
        vk.verify_strict(&msg, &ed25519_dalek::Signature::from_slice(&a.signature).unwrap()).unwrap();
        assert_eq!(a.auth_data.len(), 37);
        assert_eq!(a.auth_data[32], UP | BE | BS);
    }

    #[test]
    fn uv_only_within_five_minutes_of_a_full_unlock() {
        let unlocked = 1_800_000_000_000;
        assert!(uv_allowed(unlocked, unlocked));
        assert!(uv_allowed(unlocked, unlocked + UV_WINDOW_MS - 1));
        assert!(!uv_allowed(unlocked, unlocked + UV_WINDOW_MS));
        assert!(!uv_allowed(unlocked, unlocked + 2 * 60 * 60 * 1000), "destravado há 2 horas");
        assert!(!uv_allowed(0, unlocked), "nunca destravado por completo");
    }
}
