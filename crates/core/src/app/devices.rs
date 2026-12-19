//! Dispositivos da conta (lista e revogação) e o Emergency Kit.

use crate::crypto::device::DeviceRevocation;
use crate::crypto::server_identity::display_fingerprint;
use omapasswd_proto::api::{DeviceSummary, RevokeDeviceRequest};
use secrecy::SecretString;

use super::device::{AccountError, DeviceFile};
use super::{AccountCtx, Error, now_ms};

/// Os dispositivos da conta, como o servidor os conhece.
pub async fn list(acc: &AccountCtx) -> Result<Vec<DeviceSummary>, Error> {
    let (client, token) = acc.client().await?;
    client
        .http()
        .get(client.url("/v1/devices"))
        .bearer_auth(&token)
        .send()
        .await
        .and_then(|r| r.error_for_status())
        .map_err(Error::internal)?
        .json()
        .await
        .map_err(Error::internal)
}

/// Revoga um dispositivo: o servidor encerra as sessões dele, e a revogação
/// assinada pela conta faz os outros dispositivos pararem de confiar na chave
/// dele. Com `lost_or_stolen`, quem chama oferece o fluxo de conta comprometida.
pub async fn revoke(acc: &AccountCtx, device_id: &str, lost_or_stolen: bool) -> Result<(), Error> {
    if device_id == acc.device.device_id {
        return Err(Error::Invalid("este é o dispositivo atual".into()));
    }
    let (client, token) = acc.client().await?;
    let revocation =
        DeviceRevocation::issue(&acc.sign, &acc.device.account_id, device_id, now_ms()).map_err(Error::internal)?;
    client
        .http()
        .post(client.url(&format!("/v1/devices/{device_id}/revoke")))
        .bearer_auth(&token)
        .json(&RevokeDeviceRequest {
            lost_or_stolen,
            revocation: Some(serde_json::to_vec(&revocation).expect("serializa")),
        })
        .send()
        .await
        .and_then(|r| r.error_for_status())
        .map_err(Error::internal)?;
    Ok(())
}

/// O conteúdo do Emergency Kit.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Kit {
    pub account_id: String,
    pub email: String,
    pub server_url: String,
    pub secret_key: String,
    pub server_fingerprint: String,
}

impl Kit {
    pub fn of(device: &DeviceFile) -> Result<Self, Error> {
        let key = device.server_key().map_err(Error::internal)?;
        Ok(Self {
            account_id: device.account_id.clone(),
            email: device.email.clone(),
            server_url: device.server_url.clone(),
            secret_key: device.secret_key.clone(),
            server_fingerprint: display_fingerprint(&key),
        })
    }

    /// O Kit mostra a Secret Key: só sai com a senha mestra conferida de
    /// novo, mesmo com o cofre destravado.
    pub fn with_password(device: &DeviceFile, password: &SecretString) -> Result<Self, AccountError> {
        device.unlock(password)?;
        Self::of(device).map_err(|e| AccountError::Invalid(e.to_string()))
    }

    /// O texto do QR impresso no Kit.
    pub fn qr(&self) -> String {
        super::enroll::KitQr {
            server_url: self.server_url.clone(),
            email: self.email.clone(),
            secret_key: self.secret_key.clone(),
        }
        .encode()
    }
}
