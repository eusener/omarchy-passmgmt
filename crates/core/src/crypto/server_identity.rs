//! Identidade do servidor no estilo SSH.
//!
//! O servidor tem um par de assinatura composto (Ed25519 + ML-DSA-65). O
//! cliente fixa a chave pública no primeiro acesso, depois que o usuário
//! confere a impressão digital, como no `known_hosts`.
//!
//! O TLS termina num proxy (Caddy), então o servidor não enxerga a sessão TLS
//! do cliente. Em vez de assinar a sessão, o servidor **atesta os
//! certificados** que o proxy apresenta: publica, assinado, o SHA-256 de cada
//! certificado folha visto recentemente. O cliente captura o certificado da
//! própria conexão e só confia nela se o hash estiver numa atestação recente
//! da chave fixada. Um intermediário com outro certificado, mesmo emitido por
//! uma CA confiável, não tem como obter essa atestação.
//!
//! Trocar a chave exige um registro assinado pela chave anterior e pela nova;
//! sem ele, o cliente mostra "identidade do servidor alterada" e recusa.

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use super::sign::{CompositeSignature, SigningPublicKey, SigningSecretKey};
use super::{CryptoError, Purpose, Result};

/// Validade de uma atestação de certificado.
pub const ATTESTATION_MAX_AGE_MS: i64 = 7 * 24 * 60 * 60 * 1000;
/// Tolerância a relógio adiantado do servidor.
const CLOCK_SKEW_MS: i64 = 5 * 60 * 1000;

/// Documento publicado em `GET /v1/identity`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct IdentityDocument {
    #[serde(with = "b64")]
    pub public_key: Vec<u8>,
    /// Rotações em ordem, da mais antiga para a mais nova.
    #[serde(default)]
    pub rotations: Vec<KeyRotation>,
    pub attestation: CertAttestation,
}

/// Atestação: "estes certificados TLS são meus", assinada pela chave atual.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CertAttestation {
    #[serde(with = "b64_list")]
    pub cert_sha256: Vec<Vec<u8>>,
    pub issued_at: i64,
    #[serde(with = "b64")]
    pub signature: Vec<u8>,
}

/// Troca da chave de identidade, assinada pela chave antiga e pela nova.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct KeyRotation {
    #[serde(with = "b64")]
    pub old_public_key: Vec<u8>,
    #[serde(with = "b64")]
    pub new_public_key: Vec<u8>,
    pub rotated_at: i64,
    #[serde(with = "b64")]
    pub signed_by_old: Vec<u8>,
    #[serde(with = "b64")]
    pub signed_by_new: Vec<u8>,
}

fn attestation_message(hashes: &[Vec<u8>], issued_at: i64) -> Vec<u8> {
    let mut m = Vec::with_capacity(16 + hashes.len() * 32);
    m.extend_from_slice(&issued_at.to_be_bytes());
    m.extend_from_slice(&(hashes.len() as u32).to_be_bytes());
    for h in hashes {
        m.extend_from_slice(&(h.len() as u32).to_be_bytes());
        m.extend_from_slice(h);
    }
    m
}

fn rotation_message(old: &[u8], new: &[u8], at: i64) -> Vec<u8> {
    let mut m = Vec::new();
    for part in [old, new, &at.to_be_bytes()] {
        m.extend_from_slice(&(part.len() as u32).to_be_bytes());
        m.extend_from_slice(part);
    }
    m
}

/// SHA-256 de um certificado (DER), como entra na atestação.
pub fn cert_hash(cert_der: &[u8]) -> [u8; 32] {
    Sha256::digest(cert_der).into()
}

/// Impressão digital legível: `SHA256:` e 8 grupos de 4 dígitos hexadecimais
/// (128 bits), para conferir com `omapasswd-server admin identity show`.
pub fn display_fingerprint(public_key: &SigningPublicKey) -> String {
    let fp = public_key.fingerprint();
    let hex: Vec<String> = fp[..16]
        .chunks(2)
        .map(|c| format!("{:02x}{:02x}", c[0], c[1]))
        .collect();
    format!("SHA256:{}", hex.join(" "))
}

/// Lado do servidor.
pub struct ServerIdentity {
    key: SigningSecretKey,
}

impl ServerIdentity {
    pub fn generate() -> Result<Self> {
        Ok(Self {
            key: SigningSecretKey::generate()?,
        })
    }

    pub fn from_bytes(bytes: [u8; 64]) -> Self {
        Self {
            key: SigningSecretKey::from_bytes(bytes),
        }
    }

    pub fn secret_bytes(&self) -> &[u8; 64] {
        self.key.expose()
    }

    pub fn public_key(&self) -> SigningPublicKey {
        self.key.public_key()
    }

    pub fn attest(&self, cert_hashes: &[[u8; 32]], now: i64) -> Result<CertAttestation> {
        let hashes: Vec<Vec<u8>> = cert_hashes.iter().map(|h| h.to_vec()).collect();
        let sig = self.key.sign(
            Purpose::ServerTlsAttestation,
            &attestation_message(&hashes, now),
        )?;
        Ok(CertAttestation {
            cert_sha256: hashes,
            issued_at: now,
            signature: sig.as_bytes().to_vec(),
        })
    }

    /// Gera a próxima chave e o registro de troca assinado pelas duas.
    pub fn rotate(&self, now: i64) -> Result<(ServerIdentity, KeyRotation)> {
        let next = ServerIdentity::generate()?;
        let old = self.public_key().as_bytes().to_vec();
        let new = next.public_key().as_bytes().to_vec();
        let m = rotation_message(&old, &new, now);
        let rotation = KeyRotation {
            signed_by_old: self
                .key
                .sign(Purpose::ServerKeyRotation, &m)?
                .as_bytes()
                .to_vec(),
            signed_by_new: next
                .key
                .sign(Purpose::ServerKeyRotation, &m)?
                .as_bytes()
                .to_vec(),
            old_public_key: old,
            new_public_key: new,
            rotated_at: now,
        };
        Ok((next, rotation))
    }
}

/// Cabeça de um log de cofre, assinada pelo servidor em cada resposta.
/// Duas cabeças assinadas incompatíveis para o mesmo cofre são prova de que
/// o servidor mostrou versões diferentes a dispositivos diferentes (fork).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SignedHead {
    pub vault_id: String,
    /// `members` ou `items`.
    pub log: String,
    pub seq: u64,
    #[serde(with = "b64")]
    pub hash: Vec<u8>,
    pub timestamp: i64,
    #[serde(with = "b64")]
    pub signature: Vec<u8>,
}

fn head_message(vault_id: &str, log: &str, seq: u64, hash: &[u8], timestamp: i64) -> Vec<u8> {
    let mut m = Vec::new();
    for p in [
        vault_id.as_bytes(),
        log.as_bytes(),
        &seq.to_be_bytes(),
        hash,
        &timestamp.to_be_bytes(),
    ] {
        m.extend_from_slice(&(p.len() as u32).to_be_bytes());
        m.extend_from_slice(p);
    }
    m
}

impl SignedHead {
    /// Confere a assinatura com a chave do servidor (fixada ou da rotação aceita).
    pub fn verify(&self, server_key: &SigningPublicKey) -> std::result::Result<(), IdentityError> {
        let sig = CompositeSignature::from_bytes(&self.signature)?;
        server_key
            .verify(
                Purpose::ServerHead,
                &head_message(
                    &self.vault_id,
                    &self.log,
                    self.seq,
                    &self.hash,
                    self.timestamp,
                ),
                &sig,
            )
            .map_err(|_| IdentityError::Invalid)
    }
}

impl ServerIdentity {
    pub fn sign_head(
        &self,
        vault_id: &str,
        log: &str,
        seq: u64,
        hash: &[u8],
        now: i64,
    ) -> Result<SignedHead> {
        let sig = self.key.sign(
            Purpose::ServerHead,
            &head_message(vault_id, log, seq, hash, now),
        )?;
        Ok(SignedHead {
            vault_id: vault_id.into(),
            log: log.into(),
            seq,
            hash: hash.to_vec(),
            timestamp: now,
            signature: sig.as_bytes().to_vec(),
        })
    }
}

/// Resultado de uma conexão conferida.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Verified {
    /// A chave atual do servidor (diferente da fixada se houve rotação válida).
    pub current: SigningPublicKey,
    pub rotated: bool,
}

/// Por que o cliente recusou a identidade do servidor.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum IdentityError {
    #[error("a identidade do servidor mudou sem uma troca assinada pela chave anterior")]
    Changed,
    #[error("o certificado TLS desta conexão não está atestado pelo servidor")]
    CertificateNotAttested,
    #[error("a atestação do certificado está vencida ou no futuro")]
    StaleAttestation,
    #[error("documento de identidade inválido")]
    Invalid,
}

impl From<CryptoError> for IdentityError {
    fn from(_: CryptoError) -> Self {
        IdentityError::Invalid
    }
}

fn check_attestation(
    key: &SigningPublicKey,
    att: &CertAttestation,
    observed: &[u8; 32],
    now: i64,
) -> std::result::Result<(), IdentityError> {
    let sig = CompositeSignature::from_bytes(&att.signature)?;
    key.verify(
        Purpose::ServerTlsAttestation,
        &attestation_message(&att.cert_sha256, att.issued_at),
        &sig,
    )
    .map_err(|_| IdentityError::Invalid)?;
    if att.issued_at > now + CLOCK_SKEW_MS || now - att.issued_at > ATTESTATION_MAX_AGE_MS {
        return Err(IdentityError::StaleAttestation);
    }
    if !att
        .cert_sha256
        .iter()
        .any(|h| h.as_slice() == observed.as_slice())
    {
        return Err(IdentityError::CertificateNotAttested);
    }
    Ok(())
}

/// Primeiro acesso: confere a coerência do documento e devolve a chave e a
/// impressão digital para o usuário confirmar antes de fixar.
pub fn first_contact(
    doc: &IdentityDocument,
    observed_cert: &[u8; 32],
    now: i64,
) -> std::result::Result<(SigningPublicKey, String), IdentityError> {
    let key = SigningPublicKey::from_bytes(&doc.public_key)?;
    check_attestation(&key, &doc.attestation, observed_cert, now)?;
    let fp = display_fingerprint(&key);
    Ok((key, fp))
}

/// Conexões seguintes: a chave fixada (ou uma cadeia de rotações válida a
/// partir dela) precisa atestar o certificado desta conexão.
pub fn verify(
    pinned: &SigningPublicKey,
    doc: &IdentityDocument,
    observed_cert: &[u8; 32],
    now: i64,
) -> std::result::Result<Verified, IdentityError> {
    let mut current = pinned.clone();
    let mut rotated = false;
    if doc.public_key != pinned.as_bytes().as_slice() {
        // Segue a cadeia a partir da chave fixada.
        let start = doc
            .rotations
            .iter()
            .position(|r| r.old_public_key == current.as_bytes().as_slice())
            .ok_or(IdentityError::Changed)?;
        for r in &doc.rotations[start..] {
            if r.old_public_key != current.as_bytes().as_slice() {
                return Err(IdentityError::Changed);
            }
            let next = SigningPublicKey::from_bytes(&r.new_public_key)?;
            let m = rotation_message(&r.old_public_key, &r.new_public_key, r.rotated_at);
            let by_old = CompositeSignature::from_bytes(&r.signed_by_old)?;
            let by_new = CompositeSignature::from_bytes(&r.signed_by_new)?;
            if current
                .verify(Purpose::ServerKeyRotation, &m, &by_old)
                .is_err()
                || next
                    .verify(Purpose::ServerKeyRotation, &m, &by_new)
                    .is_err()
            {
                return Err(IdentityError::Changed);
            }
            current = next;
            rotated = true;
        }
        if doc.public_key != current.as_bytes().as_slice() {
            return Err(IdentityError::Changed);
        }
    }
    check_attestation(&current, &doc.attestation, observed_cert, now)?;
    Ok(Verified { current, rotated })
}

mod b64 {
    use base64::Engine;
    use base64::engine::general_purpose::URL_SAFE_NO_PAD;
    use serde::{Deserialize, Deserializer, Serializer};

    pub fn serialize<S: Serializer>(b: &[u8], s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(&URL_SAFE_NO_PAD.encode(b))
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Vec<u8>, D::Error> {
        URL_SAFE_NO_PAD
            .decode(String::deserialize(d)?)
            .map_err(serde::de::Error::custom)
    }
}

mod b64_list {
    use base64::Engine;
    use base64::engine::general_purpose::URL_SAFE_NO_PAD;
    use serde::{Deserialize, Deserializer, Serializer, ser::SerializeSeq};

    pub fn serialize<S: Serializer>(v: &[Vec<u8>], s: S) -> Result<S::Ok, S::Error> {
        let mut seq = s.serialize_seq(Some(v.len()))?;
        for b in v {
            seq.serialize_element(&URL_SAFE_NO_PAD.encode(b))?;
        }
        seq.end()
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Vec<Vec<u8>>, D::Error> {
        Vec::<String>::deserialize(d)?
            .into_iter()
            .map(|t| URL_SAFE_NO_PAD.decode(t).map_err(serde::de::Error::custom))
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOW: i64 = 1_800_000_000_000;

    fn doc(
        id: &ServerIdentity,
        certs: &[[u8; 32]],
        at: i64,
        rotations: Vec<KeyRotation>,
    ) -> IdentityDocument {
        IdentityDocument {
            public_key: id.public_key().as_bytes().to_vec(),
            rotations,
            attestation: id.attest(certs, at).unwrap(),
        }
    }

    #[test]
    fn first_contact_then_pinned_verification() {
        let id = ServerIdentity::generate().unwrap();
        let cert = cert_hash(b"certificado do caddy");
        let d = doc(&id, &[cert], NOW, vec![]);
        let (pinned, fp) = first_contact(&d, &cert, NOW).unwrap();
        assert!(fp.starts_with("SHA256:") && fp.len() == 7 + 8 * 4 + 7);
        let v = verify(&pinned, &d, &cert, NOW + 1000).unwrap();
        assert!(!v.rotated);
        // Ida e volta em JSON, como trafega.
        let back: IdentityDocument =
            serde_json::from_str(&serde_json::to_string(&d).unwrap()).unwrap();
        assert_eq!(back, d);
    }

    #[test]
    fn interceptor_certificate_is_refused() {
        let id = ServerIdentity::generate().unwrap();
        let real = cert_hash(b"real");
        let d = doc(&id, &[real], NOW, vec![]);
        let pinned = id.public_key();
        // O intermediário repassa o documento real, mas a conexão usa o certificado dele.
        let mitm = cert_hash(b"certificado do intermediario");
        assert_eq!(
            verify(&pinned, &d, &mitm, NOW),
            Err(IdentityError::CertificateNotAttested)
        );
        assert_eq!(
            first_contact(&d, &mitm, NOW).err(),
            Some(IdentityError::CertificateNotAttested)
        );
    }

    #[test]
    fn changed_key_without_signed_rotation_is_refused() {
        let id = ServerIdentity::generate().unwrap();
        let impostor = ServerIdentity::generate().unwrap();
        let cert = cert_hash(b"c");
        let d = doc(&impostor, &[cert], NOW, vec![]);
        assert_eq!(
            verify(&id.public_key(), &d, &cert, NOW),
            Err(IdentityError::Changed)
        );
        // Rotação forjada pelo impostor (sem a chave antiga) também.
        let (_, mut forged) = impostor.rotate(NOW).unwrap();
        forged.old_public_key = id.public_key().as_bytes().to_vec();
        let d = doc(&impostor, &[cert], NOW, vec![forged]);
        assert_eq!(
            verify(&id.public_key(), &d, &cert, NOW),
            Err(IdentityError::Changed)
        );
    }

    #[test]
    fn signed_rotation_chain_is_followed() {
        let v1 = ServerIdentity::generate().unwrap();
        let (v2, r1) = v1.rotate(NOW).unwrap();
        let (v3, r2) = v2.rotate(NOW + 1).unwrap();
        let cert = cert_hash(b"c");
        let d = doc(&v3, &[cert], NOW + 2, vec![r1, r2]);
        let out = verify(&v1.public_key(), &d, &cert, NOW + 3).unwrap();
        assert!(out.rotated);
        assert_eq!(out.current, v3.public_key());
        // Quem já fixou a v2 também acompanha.
        assert_eq!(
            verify(&v2.public_key(), &d, &cert, NOW + 3)
                .unwrap()
                .current,
            v3.public_key()
        );
    }

    #[test]
    fn stale_or_future_attestation_is_refused() {
        let id = ServerIdentity::generate().unwrap();
        let cert = cert_hash(b"c");
        let old = doc(&id, &[cert], NOW - ATTESTATION_MAX_AGE_MS - 1, vec![]);
        assert_eq!(
            verify(&id.public_key(), &old, &cert, NOW),
            Err(IdentityError::StaleAttestation)
        );
        let future = doc(&id, &[cert], NOW + 60 * 60 * 1000, vec![]);
        assert_eq!(
            verify(&id.public_key(), &future, &cert, NOW),
            Err(IdentityError::StaleAttestation)
        );
    }

    #[test]
    fn signed_heads_verify_only_with_the_server_key() {
        let id = ServerIdentity::generate().unwrap();
        let head = id.sign_head("v", "items", 3, &[7; 32], NOW).unwrap();
        assert!(head.verify(&id.public_key()).is_ok());
        let other = ServerIdentity::generate().unwrap();
        assert!(head.verify(&other.public_key()).is_err());
        let mut tampered = head.clone();
        tampered.seq = 4;
        assert!(tampered.verify(&id.public_key()).is_err());
    }

    #[test]
    fn tampered_attestation_is_refused() {
        let id = ServerIdentity::generate().unwrap();
        let cert = cert_hash(b"c");
        let mut d = doc(&id, &[cert], NOW, vec![]);
        let mitm = cert_hash(b"m");
        d.attestation.cert_sha256.push(mitm.to_vec());
        assert_eq!(
            verify(&id.public_key(), &d, &mitm, NOW),
            Err(IdentityError::Invalid)
        );
    }
}
