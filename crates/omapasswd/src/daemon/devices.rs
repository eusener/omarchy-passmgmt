//! Dispositivos da conta: Emergency Kit, inclusão por QR, lista e revogação.
//!
//! Inclusão por QR, do lado do dispositivo já logado (L) e do novo (N):
//!
//! ```text
//! L  pair.start      cria a oferta, publica a chave efêmera e devolve o texto do QR;
//!                    uma tarefa espera o pedido por até 5 minutos e responde com a
//!                    Secret Key, o e-mail e a chave do servidor fixada
//! N  pair.join       lê o QR, envia o pedido, espera a resposta e guarda a carga
//!                    na memória; devolve só e-mail e servidor
//! N  account.add     com `pairing`, usa a carga: falta só a senha mestra, e a chave
//!                    do servidor vem de L, então não há impressão digital a conferir
//! ```

use std::time::Duration;

use omapasswd_core::crypto::device::DeviceRevocation;
use omapasswd_core::crypto::pairing::{NewDevice, Offer, PairingPayload, QrData};
use omapasswd_core::crypto::server_identity::display_fingerprint;
use omapasswd_core::net::{self, SecureClient};
use omapasswd_proto::api::{
    DeviceSummary, PairingCreateRequest, PairingCreateResponse, PairingFetchRequest, PairingFetchResponse,
    PairingOfferResponse, PairingRequestBody, PairingResponseBody, PairingStatus, RevokeDeviceRequest,
};
use omapasswd_proto::b64;
use omapasswd_proto::ipc::codes;
use serde_json::{Value, json};

use super::accounts::{self, DeviceFile};
use super::session::{Event, MethodError, MethodResult, OpenAccount};

/// Validade do QR de pareamento (o servidor também a impõe).
pub const PAIRING_TTL: Duration = Duration::from_secs(5 * 60);
const POLL: Duration = Duration::from_secs(2);

fn internal(e: impl std::fmt::Display) -> MethodError {
    MethodError::new(codes::INTERNAL, e.to_string())
}

/// O que as operações de dispositivo precisam de uma conta destravada, tirado
/// dela antes de qualquer espera de rede (o cache SQLite não atravessa `await`).
pub struct AccountCtx {
    pub device: DeviceFile,
    pub sign: omapasswd_core::crypto::sign::SigningSecretKey,
    token: String,
}

impl OpenAccount {
    pub fn ctx(&self) -> Result<AccountCtx, MethodError> {
        Ok(AccountCtx {
            device: self.device.clone(),
            sign: self.unlocked.private.sign.clone(),
            token: self.device.session_token(&self.unlocked).map_err(internal)?,
        })
    }
}

impl AccountCtx {
    /// Cliente preso à identidade fixada, com o token da sessão.
    pub async fn client(&self) -> Result<(SecureClient, String), MethodError> {
        let key = self.device.server_key().map_err(internal)?;
        let (client, _) = SecureClient::connect(&self.device.server_url, &key, accounts::now_ms())
            .await
            .map_err(|e| MethodError::new(codes::UNAVAILABLE, format!("servidor inacessível: {e}")))?;
        Ok((client, self.token.clone()))
    }
}

/// O conteúdo do Emergency Kit de uma conta.
pub fn kit(device: &DeviceFile) -> MethodResult {
    let key = device.server_key().map_err(internal)?;
    Ok(json!({
        "account_id": device.account_id,
        "email": device.email,
        "server_url": device.server_url,
        "secret_key": device.secret_key,
        "server_fingerprint": display_fingerprint(&key),
    }))
}

/// Começa a inclusão de um dispositivo novo: devolve o texto do QR e deixa uma
/// tarefa respondendo ao pedido quando ele chegar.
pub async fn pair_start(acc: &AccountCtx, events: tokio::sync::broadcast::Sender<Event>) -> MethodResult {
    let (client, token) = acc.client().await?;
    let offer = Offer::create().map_err(internal)?;
    let created: PairingCreateResponse = client
        .http()
        .post(client.url("/v1/pairings"))
        .bearer_auth(&token)
        .json(&PairingCreateRequest { offer: offer.public_key().as_bytes().to_vec() })
        .send()
        .await
        .and_then(|r| r.error_for_status())
        .map_err(internal)?
        .json()
        .await
        .map_err(internal)?;
    let qr = offer.qr(&acc.device.server_url, &created.pairing_id).encode().to_string();
    let payload = PairingPayload {
        server_url: acc.device.server_url.clone(),
        email: acc.device.email.clone(),
        account_id: acc.device.account_id.clone(),
        secret_key: acc.device.secret_key.clone(),
        server_identity: Some(acc.device.server_identity.clone()),
    };
    let pairing_id = created.pairing_id.clone();
    tokio::spawn(async move {
        let outcome = answer_pairing(&client, &token, &offer, &pairing_id, &payload).await;
        let (method, params) = match outcome {
            Ok(()) => ("paired", json!({ "pairing_id": pairing_id })),
            Err(e) => ("pair_failed", json!({ "pairing_id": pairing_id, "error": e })),
        };
        let _ = events.send(Event { method: method.into(), params });
    });
    Ok(json!({ "qr": qr, "pairing_id": created.pairing_id, "expires_in": created.expires_in }))
}

async fn answer_pairing(
    client: &SecureClient,
    token: &str,
    offer: &Offer,
    pairing_id: &str,
    payload: &PairingPayload,
) -> Result<(), String> {
    let deadline = tokio::time::Instant::now() + PAIRING_TTL;
    let request = loop {
        if tokio::time::Instant::now() > deadline {
            return Err("o QR expirou sem ser usado".into());
        }
        let status: PairingStatus = client
            .http()
            .get(client.url(&format!("/v1/pairings/{pairing_id}")))
            .bearer_auth(token)
            .send()
            .await
            .and_then(|r| r.error_for_status())
            .map_err(|e| e.to_string())?
            .json()
            .await
            .map_err(|e| e.to_string())?;
        if let Some(r) = status.request {
            break r;
        }
        tokio::time::sleep(POLL).await;
    };
    // Um pedido que não veio de quem viu o QR falha aqui, e nada é enviado.
    let key = offer.accept(pairing_id, &request).map_err(|_| "pedido de pareamento inválido".to_owned())?;
    let sealed = Offer::seal_payload(&key, pairing_id, payload).map_err(|e| e.to_string())?;
    client
        .http()
        .post(client.url(&format!("/v1/pairings/{pairing_id}/response")))
        .bearer_auth(token)
        .json(&PairingResponseBody { response: sealed })
        .send()
        .await
        .and_then(|r| r.error_for_status())
        .map_err(|e| e.to_string())?;
    Ok(())
}

/// Lado do dispositivo novo: troca o QR pela carga com a Secret Key.
pub async fn pair_join(qr_text: &str) -> Result<PairingPayload, MethodError> {
    let qr = QrData::parse(qr_text).map_err(|e| MethodError::new(codes::INVALID_PARAMS, e.to_string()))?;
    // A chave do servidor ainda não é conhecida: a sessão usa a que ele
    // apresenta, e ela é conferida com a que vem do outro dispositivo.
    let (presented, _) = net::first_contact(&qr.server_url, accounts::now_ms())
        .await
        .map_err(|e| MethodError::new(codes::UNAVAILABLE, format!("servidor inacessível: {e}")))?;
    let (client, _) = SecureClient::connect(&qr.server_url, &presented, accounts::now_ms())
        .await
        .map_err(|e| MethodError::new(codes::UNAVAILABLE, e.to_string()))?;
    let expired = || MethodError::new(codes::NOT_FOUND, "QR expirado ou já usado: gere outro no dispositivo logado");
    let r = client
        .http()
        .get(client.url(&format!("/v1/pairings/{}/offer", qr.pairing_id)))
        .send()
        .await
        .map_err(internal)?;
    if !r.status().is_success() {
        return Err(expired());
    }
    let offer: PairingOfferResponse = r.json().await.map_err(internal)?;
    let (request, device) = NewDevice::request(&qr, &offer.offer)
        .map_err(|_| MethodError::new(codes::INTERNAL, "a chave do QR não confere com a do servidor"))?;
    let fetch_token = b64::encode(&omapasswd_core::crypto::random_array::<32>().map_err(internal)?);
    let r = client
        .http()
        .post(client.url(&format!("/v1/pairings/{}/request", qr.pairing_id)))
        .json(&PairingRequestBody { request, fetch_token: fetch_token.clone() })
        .send()
        .await
        .map_err(internal)?;
    if !r.status().is_success() {
        return Err(expired());
    }
    let deadline = tokio::time::Instant::now() + Duration::from_secs(60);
    let response = loop {
        if tokio::time::Instant::now() > deadline {
            return Err(MethodError::new(codes::UNAVAILABLE, "o dispositivo logado não respondeu"));
        }
        let r = client
            .http()
            .post(client.url(&format!("/v1/pairings/{}/fetch", qr.pairing_id)))
            .json(&PairingFetchRequest { fetch_token: fetch_token.clone() })
            .send()
            .await
            .map_err(internal)?;
        if r.status().is_success() {
            let got: PairingFetchResponse = r.json().await.map_err(internal)?;
            if let Some(resp) = got.response {
                break resp;
            }
        }
        tokio::time::sleep(POLL).await;
    };
    let payload = device.open_payload(&response).map_err(internal)?;
    if payload.server_identity.as_deref() != Some(b64::encode(presented.as_bytes()).as_str()) {
        return Err(MethodError::new(
            codes::INTERNAL,
            "o servidor apresentou uma identidade diferente da que o outro dispositivo conhece",
        ));
    }
    Ok(payload)
}

/// Impressão digital da chave que veio do outro dispositivo, já conferida.
pub fn payload_fingerprint(payload: &PairingPayload) -> Result<String, MethodError> {
    let bytes = b64::decode(payload.server_identity.as_deref().unwrap_or_default()).map_err(internal)?;
    let key = omapasswd_core::crypto::sign::SigningPublicKey::from_bytes(&bytes).map_err(internal)?;
    Ok(display_fingerprint(&key))
}

pub async fn list(acc: &AccountCtx) -> MethodResult {
    let (client, token) = acc.client().await?;
    let list: Vec<DeviceSummary> = client
        .http()
        .get(client.url("/v1/devices"))
        .bearer_auth(&token)
        .send()
        .await
        .and_then(|r| r.error_for_status())
        .map_err(internal)?
        .json()
        .await
        .map_err(internal)?;
    Ok(Value::Array(
        list.into_iter()
            .map(|d| {
                json!({
                    "device_id": d.device_id,
                    "name": d.name,
                    "kind": d.kind,
                    "created_at": d.created_at,
                    "last_seen_at": d.last_seen_at,
                    "current": d.current,
                })
            })
            .collect(),
    ))
}

/// Revoga um dispositivo: o servidor encerra as sessões dele, e a revogação
/// assinada pela conta faz os outros dispositivos pararem de confiar na chave
/// dele na rede local.
pub async fn revoke(acc: &AccountCtx, device_id: &str, lost_or_stolen: bool) -> MethodResult {
    if device_id == acc.device.device_id {
        return Err(MethodError::new(codes::INVALID_PARAMS, "este é o dispositivo atual"));
    }
    let (client, token) = acc.client().await?;
    let revocation =
        DeviceRevocation::issue(&acc.sign, &acc.device.account_id, device_id, accounts::now_ms()).map_err(internal)?;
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
        .map_err(internal)?;
    // Com o dispositivo roubado, a Secret Key e uma cópia cifrada do cofre
    // estão nas mãos de outra pessoa: o app oferece o fluxo de conta comprometida.
    Ok(json!({ "revoked": device_id, "offer_compromised_flow": lost_or_stolen }))
}
