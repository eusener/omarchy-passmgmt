//! Inclusão de dispositivo por QR, de ponta a ponta, pelo relé do servidor.

mod common;

use common::{PASSWORD, client, register};
use omapasswd_core::crypto::kdf::{self, SecretKey};
use omapasswd_core::crypto::pairing::{NewDevice, Offer, PairingPayload, QrData};
use omapasswd_proto::api::{
    DeviceInfo, LoginRequest, PairingCreateRequest, PairingCreateResponse, PairingFetchRequest,
    PairingFetchResponse, PairingOfferResponse, PairingRequestBody, PairingResponseBody,
    PairingStatus, PreloginRequest, PreloginResponse,
};
use secrecy::SecretString;

const SERVER: &str = "https://senhas.exemplo.com";

#[tokio::test]
async fn new_device_gets_the_secret_key_and_logs_in_with_only_the_password() {
    let s = common::start().await;
    let (home, new) = register(&s, "eu@exemplo.com").await;
    let c = client();

    // Desktop (logado): cria a oferta e mostra o QR.
    let offer = Offer::create().unwrap();
    let created: PairingCreateResponse = c
        .post(format!("{}/v1/pairings", s.base))
        .bearer_auth(&home.session_token)
        .json(&PairingCreateRequest {
            offer: offer.public_key().as_bytes().to_vec(),
        })
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    let qr_text = offer.qr(SERVER, &created.pairing_id).encode();

    // Notebook (novo): lê o QR, baixa e confere a chave, envia o pedido.
    let qr = QrData::parse(&qr_text).unwrap();
    let fetched: PairingOfferResponse = c
        .get(format!("{}/v1/pairings/{}/offer", s.base, qr.pairing_id))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    let (request, device) = NewDevice::request(&qr, &fetched.offer).unwrap();
    let fetch_token = "t".repeat(43);
    let r = c
        .post(format!("{}/v1/pairings/{}/request", s.base, qr.pairing_id))
        .json(&PairingRequestBody {
            request,
            fetch_token: fetch_token.clone(),
        })
        .send()
        .await
        .unwrap();
    assert_eq!(r.status(), 204);
    // A oferta deixa de ser servida depois do pedido.
    assert_eq!(
        c.get(format!("{}/v1/pairings/{}/offer", s.base, qr.pairing_id))
            .send()
            .await
            .unwrap()
            .status(),
        404
    );

    // Desktop: recebe o pedido, confere e responde com a Secret Key.
    let status: PairingStatus = c
        .get(format!("{}/v1/pairings/{}", s.base, created.pairing_id))
        .bearer_auth(&home.session_token)
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    let key = offer
        .accept(&created.pairing_id, &status.request.unwrap())
        .unwrap();
    let payload = PairingPayload {
        server_url: SERVER.into(),
        email: "eu@exemplo.com".into(),
        account_id: new.record.account_id.clone(),
        secret_key: new.secret_key.to_display().to_string(),
        server_identity: None,
    };
    let sealed = Offer::seal_payload(&key, &created.pairing_id, &payload).unwrap();
    // O servidor guarda só texto cifrado: a Secret Key não aparece.
    assert!(!String::from_utf8_lossy(&sealed).contains("OP1-"));
    let r = c
        .post(format!(
            "{}/v1/pairings/{}/response",
            s.base, created.pairing_id
        ))
        .bearer_auth(&home.session_token)
        .json(&PairingResponseBody { response: sealed })
        .send()
        .await
        .unwrap();
    assert_eq!(r.status(), 204);

    // Notebook: busca a resposta (uma vez só), decifra e entra só com a senha.
    let got: PairingFetchResponse = c
        .post(format!("{}/v1/pairings/{}/fetch", s.base, qr.pairing_id))
        .json(&PairingFetchRequest {
            fetch_token: fetch_token.clone(),
        })
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    let received = device.open_payload(&got.response.unwrap()).unwrap();
    assert_eq!(received, payload);
    let again = c
        .post(format!("{}/v1/pairings/{}/fetch", s.base, qr.pairing_id))
        .json(&PairingFetchRequest { fetch_token })
        .send()
        .await
        .unwrap();
    assert_eq!(again.status(), 404, "a resposta é entregue uma vez só");

    let secret_key = SecretKey::parse(&received.secret_key).unwrap();
    let pre: PreloginResponse = c
        .post(format!("{}/v1/prelogin", s.base))
        .json(&PreloginRequest {
            email: received.email.clone(),
        })
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    let params = kdf::KdfParams {
        memory_kib: pre.kdf_params.memory_kib,
        iterations: pre.kdf_params.iterations,
        parallelism: pre.kdf_params.parallelism,
    };
    let derived = kdf::derive(
        &SecretString::from(PASSWORD),
        &secret_key,
        &kdf::KdfSalt(pre.kdf_salt.try_into().unwrap()),
        &params,
        pre.account_id.as_bytes(),
    )
    .unwrap();
    let r = c
        .post(format!("{}/v1/login", s.base))
        .json(&LoginRequest {
            email: received.email.clone(),
            auth_secret: derived.auth.expose().to_vec(),
            device: DeviceInfo {
                name: "notebook".into(),
                kind: "desktop".into(),
            },
        })
        .send()
        .await
        .unwrap();
    assert_eq!(r.status(), 200);
}

async fn new_pairing(s: &common::TestServer, token: &str) -> (Offer, String) {
    let offer = Offer::create().unwrap();
    let created: PairingCreateResponse = client()
        .post(format!("{}/v1/pairings", s.base))
        .bearer_auth(token)
        .json(&PairingCreateRequest {
            offer: offer.public_key().as_bytes().to_vec(),
        })
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    (offer, created.pairing_id)
}

#[tokio::test]
async fn expired_qr_is_refused() {
    let s = common::start().await;
    let (home, _) = register(&s, "eu@exemplo.com").await;
    let (_, id) = new_pairing(&s, &home.session_token).await;
    // Lido depois de 5 minutos.
    let db = s.pool.get().await.unwrap();
    db.execute(
        "UPDATE pairings SET expires_at = now() - interval '1 second'",
        &[],
    )
    .await
    .unwrap();
    assert_eq!(
        client()
            .get(format!("{}/v1/pairings/{id}/offer", s.base))
            .send()
            .await
            .unwrap()
            .status(),
        404
    );
    let r = client()
        .post(format!("{}/v1/pairings/{id}/request", s.base))
        .json(&PairingRequestBody {
            request: vec![0; 1152],
            fetch_token: "t".repeat(43),
        })
        .send()
        .await
        .unwrap();
    assert_eq!(r.status(), 404);
}

#[tokio::test]
async fn qr_is_single_use() {
    let s = common::start().await;
    let (home, _) = register(&s, "eu@exemplo.com").await;
    let (offer, id) = new_pairing(&s, &home.session_token).await;
    let qr = offer.qr(SERVER, &id);
    let (req1, _) = NewDevice::request(&qr, offer.public_key().as_bytes()).unwrap();
    let (req2, _) = NewDevice::request(&qr, offer.public_key().as_bytes()).unwrap();
    let send = |req: Vec<u8>| {
        let url = format!("{}/v1/pairings/{id}/request", s.base);
        async move {
            client()
                .post(url)
                .json(&PairingRequestBody {
                    request: req,
                    fetch_token: "t".repeat(43),
                })
                .send()
                .await
                .unwrap()
                .status()
        }
    };
    assert_eq!(send(req1).await, 204);
    assert_eq!(send(req2).await, 409);
}

#[tokio::test]
async fn pairing_of_another_account_is_invisible() {
    let s = common::start().await;
    let (a, _) = register(&s, "a@exemplo.com").await;
    let (b, _) = register(&s, "b@exemplo.com").await;
    let (_, id) = new_pairing(&s, &a.session_token).await;
    let r = client()
        .get(format!("{}/v1/pairings/{id}", s.base))
        .bearer_auth(&b.session_token)
        .send()
        .await
        .unwrap();
    assert_eq!(r.status(), 404);
}
