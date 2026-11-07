//! Chaves de dispositivo, certificadas pela conta.
//!
//! Cada dispositivo gera um par de assinatura composto no registro. A conta
//! (com a sua chave de assinatura) emite um certificado ligando
//! `(conta, dispositivo, chave pública)`. Revogar um dispositivo é um registro
//! assinado pela conta, sincronizado pelo servidor; os outros dispositivos
//! deixam de aceitar a chave revogada, por exemplo na comparação de cabeças
//! na rede local.

use serde::{Deserialize, Serialize};

use super::sign::{CompositeSignature, SigningPublicKey, SigningSecretKey};
use super::{CryptoError, Purpose, Result};

/// Certificado de um dispositivo.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeviceCertificate {
    pub account_id: String,
    pub device_id: String,
    pub public_key: Vec<u8>,
    pub issued_at: i64,
    pub signature: Vec<u8>,
}

/// Revogação de um dispositivo, assinada pela conta.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeviceRevocation {
    pub account_id: String,
    pub device_id: String,
    pub revoked_at: i64,
    pub signature: Vec<u8>,
}

fn lp(parts: &[&[u8]]) -> Vec<u8> {
    let mut m = Vec::new();
    for p in parts {
        m.extend_from_slice(&(p.len() as u32).to_be_bytes());
        m.extend_from_slice(p);
    }
    m
}

fn cert_message(account_id: &str, device_id: &str, public_key: &[u8], issued_at: i64) -> Vec<u8> {
    lp(&[
        b"certificate",
        account_id.as_bytes(),
        device_id.as_bytes(),
        public_key,
        &issued_at.to_be_bytes(),
    ])
}

fn revocation_message(account_id: &str, device_id: &str, revoked_at: i64) -> Vec<u8> {
    lp(&[
        b"revocation",
        account_id.as_bytes(),
        device_id.as_bytes(),
        &revoked_at.to_be_bytes(),
    ])
}

impl DeviceCertificate {
    /// Emite o certificado com a chave de assinatura da conta.
    pub fn issue(
        account_key: &SigningSecretKey,
        account_id: &str,
        device_id: &str,
        device_key: &SigningPublicKey,
        now: i64,
    ) -> Result<Self> {
        let pk = device_key.as_bytes().to_vec();
        let sig = account_key.sign(
            Purpose::DeviceKey,
            &cert_message(account_id, device_id, &pk, now),
        )?;
        Ok(Self {
            account_id: account_id.into(),
            device_id: device_id.into(),
            public_key: pk,
            issued_at: now,
            signature: sig.as_bytes().to_vec(),
        })
    }

    /// Confere o certificado contra a chave pública da conta e a lista de
    /// revogações já verificadas. Devolve a chave do dispositivo.
    pub fn verify(
        &self,
        account_key: &SigningPublicKey,
        account_id: &str,
        revocations: &[DeviceRevocation],
    ) -> Result<SigningPublicKey> {
        if self.account_id != account_id {
            return Err(CryptoError::Signature);
        }
        let sig = CompositeSignature::from_bytes(&self.signature)?;
        account_key.verify(
            Purpose::DeviceKey,
            &cert_message(
                &self.account_id,
                &self.device_id,
                &self.public_key,
                self.issued_at,
            ),
            &sig,
        )?;
        let revoked = revocations
            .iter()
            .filter(|r| r.verify(account_key).is_ok())
            .any(|r| r.account_id == self.account_id && r.device_id == self.device_id);
        if revoked {
            return Err(CryptoError::Signature);
        }
        SigningPublicKey::from_bytes(&self.public_key)
    }
}

impl DeviceRevocation {
    pub fn issue(
        account_key: &SigningSecretKey,
        account_id: &str,
        device_id: &str,
        now: i64,
    ) -> Result<Self> {
        let sig = account_key.sign(
            Purpose::DeviceKey,
            &revocation_message(account_id, device_id, now),
        )?;
        Ok(Self {
            account_id: account_id.into(),
            device_id: device_id.into(),
            revoked_at: now,
            signature: sig.as_bytes().to_vec(),
        })
    }

    pub fn verify(&self, account_key: &SigningPublicKey) -> Result<()> {
        let sig = CompositeSignature::from_bytes(&self.signature)?;
        account_key.verify(
            Purpose::DeviceKey,
            &revocation_message(&self.account_id, &self.device_id, self.revoked_at),
            &sig,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn issue_verify_and_revoke() {
        let account = SigningSecretKey::generate().unwrap();
        let device = SigningSecretKey::generate().unwrap();
        let cert =
            DeviceCertificate::issue(&account, "acct", "dev1", &device.public_key(), 1).unwrap();
        assert_eq!(
            cert.verify(&account.public_key(), "acct", &[]).unwrap(),
            device.public_key()
        );

        // Outra conta, ou certificado adulterado, não passam.
        let other = SigningSecretKey::generate().unwrap();
        assert!(cert.verify(&other.public_key(), "acct", &[]).is_err());
        assert!(cert.verify(&account.public_key(), "outra", &[]).is_err());
        let mut tampered = cert.clone();
        tampered.public_key = other.public_key().as_bytes().to_vec();
        assert!(tampered.verify(&account.public_key(), "acct", &[]).is_err());

        // Revogação assinada pela conta derruba o certificado.
        let rev = DeviceRevocation::issue(&account, "acct", "dev1", 2).unwrap();
        assert!(cert.verify(&account.public_key(), "acct", &[rev]).is_err());
        // Revogação forjada (assinada por outra chave) é ignorada.
        let forged = DeviceRevocation::issue(&other, "acct", "dev1", 2).unwrap();
        assert!(
            cert.verify(&account.public_key(), "acct", &[forged])
                .is_ok()
        );
    }
}
