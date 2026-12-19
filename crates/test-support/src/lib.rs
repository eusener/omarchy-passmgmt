//! Servidor de verdade para os testes do daemon e do FFI: o mesmo `router` do
//! `omapasswd-server`, servido por TLS com um certificado autoassinado
//! atestado pela chave de identidade (como no homelab), mais uma porta HTTP
//! sem TLS só para os ajudantes de cadastro.

use std::net::SocketAddr;
use std::sync::Arc;

use axum::extract::ConnectInfo;
use hyper_util::rt::{TokioExecutor, TokioIo};
use hyper_util::server::conn::auto::Builder;
use omapasswd_core::crypto::account::{NewAccount, create_account, new_id};
use omapasswd_core::crypto::kdf::KdfParams;
use omapasswd_proto::api::{DeviceInfo, KdfParamsDto, NewVault, RegisterRequest};
use omapasswd_server::{AppState, db, identity::Identity, router};
use rustls::pki_types::{PrivateKeyDer, PrivatePkcs8KeyDer};

pub const PASSWORD: &str = "senha mestra de teste";

pub struct TestServer {
    /// `https://localhost:<porta>`
    pub url: String,
    /// HTTP sem TLS, para cadastrar contas nos testes.
    pub plain: String,
    pub pool: deadpool_postgres::Pool,
    pub identity: Identity,
}

async fn fresh_database() -> String {
    let url = std::env::var("TEST_DATABASE_URL")
        .unwrap_or_else(|_| "postgres://omapasswd:omapasswd@127.0.0.1:55432/omapasswd".into());
    let (client, conn) =
        tokio_postgres::connect(&url, tokio_postgres::NoTls).await.expect("PostgreSQL de teste indisponível");
    tokio::spawn(conn);
    let name = format!("t_{}", new_id().unwrap());
    client.batch_execute(&format!("CREATE DATABASE {name}")).await.unwrap();
    format!("{}/{name}", url.rsplit_once('/').unwrap().0)
}

pub async fn start() -> TestServer {
    start_with(Identity::ephemeral(), None).await
}

/// Servidor que exige do cliente pelo menos esta versão.
pub async fn start_requiring_client(min_version: &str) -> TestServer {
    start_with(Identity::ephemeral(), Some(min_version)).await
}

/// Servidor com a chave de identidade num arquivo, que o teste pode trocar
/// (e recarregar com `identity.reload()`), como faria quem invadisse o servidor.
pub async fn start_with_identity_file(path: &std::path::Path) -> TestServer {
    let (id, rotations) = omapasswd_server::identity::load_or_create(path).unwrap();
    start_with(Identity::new(id, rotations, Some(path.to_owned())), None).await
}

async fn start_with(identity: Identity, min_client_version: Option<&str>) -> TestServer {
    omapasswd_core::net::install_crypto_provider();
    let pool = db::pool(&fresh_database().await, 8).unwrap();
    db::migrate(&pool).await.unwrap();
    let mut state = AppState::new(pool.clone());
    state.identity = identity.clone();
    if let Some(v) = min_client_version {
        state.min_client_version = v.to_owned();
    }

    let ck = rcgen::generate_simple_self_signed(vec!["localhost".to_owned()]).unwrap();
    let cert_der = ck.cert.der().clone();
    identity.observe(cert_der.as_ref());
    let config = rustls::ServerConfig::builder_with_provider(Arc::new(rustls::crypto::ring::default_provider()))
        .with_safe_default_protocol_versions()
        .unwrap()
        .with_no_client_auth()
        .with_single_cert(
            vec![cert_der],
            PrivateKeyDer::Pkcs8(PrivatePkcs8KeyDer::from(ck.signing_key.serialize_der())),
        )
        .unwrap();
    let acceptor = tokio_rustls::TlsAcceptor::from(Arc::new(config));

    let tls_listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = tls_listener.local_addr().unwrap().port();
    let app = router(state.clone());
    tokio::spawn(async move {
        loop {
            let (tcp, addr) = tls_listener.accept().await.unwrap();
            let acceptor = acceptor.clone();
            let app = app.clone().layer(axum::Extension(ConnectInfo::<SocketAddr>(addr)));
            tokio::spawn(async move {
                let Ok(tls) = acceptor.accept(tcp).await else {
                    return;
                };
                let svc = hyper_util::service::TowerToHyperService::new(app);
                let _ = Builder::new(TokioExecutor::new()).serve_connection(TokioIo::new(tls), svc).await;
            });
        }
    });

    let plain_listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let plain = format!("http://{}", plain_listener.local_addr().unwrap());
    let app = router(state);
    tokio::spawn(async move {
        axum::serve(plain_listener, app.into_make_service_with_connect_info::<SocketAddr>()).await.unwrap();
    });
    TestServer { url: format!("https://localhost:{port}"), plain, pool, identity }
}

/// Um convite novo, válido por uma hora.
pub async fn invite(s: &TestServer) -> String {
    let client = s.pool.get().await.unwrap();
    omapasswd_server::invites::create(&client, 3600, "teste").await.unwrap()
}

/// Cadastra uma conta com convite novo, como o app fará.
pub async fn register(s: &TestServer, email: &str) -> NewAccount {
    let client = s.pool.get().await.unwrap();
    let invite = omapasswd_server::invites::create(&client, 3600, "teste").await.unwrap();
    let account_id = new_id().unwrap();
    let new = create_account(&account_id, &secrecy::SecretString::from(PASSWORD), KdfParams::FLOOR).unwrap();
    let p = new.record.kdf_params;
    let req = RegisterRequest {
        invite,
        account_id,
        email: email.to_owned(),
        kdf_salt: new.record.kdf_salt.0.to_vec(),
        kdf_params: KdfParamsDto { memory_kib: p.memory_kib, iterations: p.iterations, parallelism: p.parallelism },
        auth_secret: new.auth.expose().to_vec(),
        key_record: serde_json::to_vec(&new.record).unwrap(),
        personal_vault: NewVault {
            vault_id: new.personal_vault.vault_id.clone(),
            genesis: serde_json::to_vec(&new.personal_vault.genesis).unwrap(),
            grant: serde_json::to_vec(&new.personal_vault.grant).unwrap(),
        },
        device: DeviceInfo { name: "cadastro".into(), kind: "desktop".into() },
    };
    let r = reqwest::Client::new().post(format!("{}/v1/accounts", s.plain)).json(&req).send().await.unwrap();
    assert_eq!(r.status(), 200, "{}", r.text().await.unwrap());
    new
}

/// O lado logado do pareamento (no produto, o `pair.start` do daemon): cria a
/// oferta, espera o pedido do aparelho novo e responde com a carga.
pub async fn offer_pairing(
    device: &omapasswd_core::app::DeviceFile,
    unlocked: &omapasswd_core::crypto::account::UnlockedAccount,
    client: omapasswd_core::net::SecureClient,
    heads: Vec<omapasswd_core::crypto::server_identity::SignedHead>,
) -> String {
    let token = device.session_token(unlocked).unwrap();
    let offer = omapasswd_core::crypto::pairing::Offer::create().unwrap();
    let created: omapasswd_proto::api::PairingCreateResponse = client
        .http()
        .post(client.url("/v1/pairings"))
        .bearer_auth(&token)
        .json(&omapasswd_proto::api::PairingCreateRequest { offer: offer.public_key().as_bytes().to_vec() })
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    let qr = offer.qr(&device.server_url, &created.pairing_id).encode().to_string();
    let payload = omapasswd_core::crypto::pairing::PairingPayload {
        server_url: device.server_url.clone(),
        email: device.email.clone(),
        account_id: device.account_id.clone(),
        secret_key: device.secret_key.clone(),
        server_identity: Some(device.server_identity.clone()),
        heads,
    };
    let id = created.pairing_id;
    tokio::spawn(async move {
        let request = loop {
            let st: omapasswd_proto::api::PairingStatus = client
                .http()
                .get(client.url(&format!("/v1/pairings/{id}")))
                .bearer_auth(&token)
                .send()
                .await
                .unwrap()
                .json()
                .await
                .unwrap();
            if let Some(r) = st.request {
                break r;
            }
            tokio::time::sleep(std::time::Duration::from_millis(200)).await;
        };
        let key = offer.accept(&id, &request).unwrap();
        let sealed = omapasswd_core::crypto::pairing::Offer::seal_payload(&key, &id, &payload).unwrap();
        client
            .http()
            .post(client.url(&format!("/v1/pairings/{id}/response")))
            .bearer_auth(&token)
            .json(&omapasswd_proto::api::PairingResponseBody { response: sealed })
            .send()
            .await
            .unwrap()
            .error_for_status()
            .unwrap();
    });
    qr
}
