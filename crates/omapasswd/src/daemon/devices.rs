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

use omapasswd_core::crypto::pairing::{Offer, PairingPayload};
use omapasswd_core::net::SecureClient;
use omapasswd_proto::api::{PairingCreateRequest, PairingCreateResponse, PairingResponseBody, PairingStatus};
use omapasswd_proto::ipc::codes;
use serde_json::{Value, json};

use super::accounts::DeviceFile;
use super::session::{Event, MethodError, MethodResult};

/// Validade do QR de pareamento (o servidor também a impõe).
pub const PAIRING_TTL: Duration = Duration::from_secs(5 * 60);
const POLL: Duration = Duration::from_secs(2);

fn internal(e: impl std::fmt::Display) -> MethodError {
    MethodError::new(codes::INTERNAL, e.to_string())
}

pub use omapasswd_core::app::AccountCtx;

/// O conteúdo do Emergency Kit de uma conta.
pub fn kit(device: &DeviceFile) -> MethodResult {
    let k = omapasswd_core::app::devices::Kit::of(device)?;
    Ok(json!({
        "account_id": k.account_id,
        "email": k.email,
        "server_url": k.server_url,
        "secret_key": k.secret_key,
        "server_fingerprint": k.server_fingerprint,
    }))
}

/// Começa a inclusão de um dispositivo novo: devolve o texto do QR e deixa uma
/// tarefa respondendo ao pedido quando ele chegar.
pub async fn pair_start(
    acc: &AccountCtx,
    heads: Vec<omapasswd_core::crypto::server_identity::SignedHead>,
    events: tokio::sync::broadcast::Sender<Event>,
) -> MethodResult {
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
        heads,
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

pub use omapasswd_core::app::enroll::{pair_join, payload_fingerprint};

pub async fn list(acc: &AccountCtx) -> MethodResult {
    let list = omapasswd_core::app::devices::list(acc).await?;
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

/// Revoga um dispositivo (regras no `core`). Com o dispositivo roubado, a
/// Secret Key e uma cópia cifrada do cofre estão nas mãos de outra pessoa: o
/// app oferece o fluxo de conta comprometida.
pub async fn revoke(acc: &AccountCtx, device_id: &str, lost_or_stolen: bool) -> MethodResult {
    omapasswd_core::app::devices::revoke(acc, device_id, lost_or_stolen).await?;
    Ok(json!({ "revoked": device_id, "offer_compromised_flow": lost_or_stolen }))
}
