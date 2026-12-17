//! Servidor mal configurado (o certificado do proxy não vale para o domínio
//! do `PUBLIC_URL`): o cadastro e a sincronização mostram uma mensagem fixa
//! de configuração, sem "servidor inacessível", sem alerta de identidade e
//! sem o texto que o servidor mandou.

mod support;

use std::sync::Arc;

use axum::Router;
use axum::routing::get;
use hyper_util::rt::{TokioExecutor, TokioIo};
use hyper_util::server::conn::auto::Builder;
use omapasswd::client::{Client, ClientError};
use omapasswd::daemon::{server, session::Daemon};
use omapasswd_core::net::NetError;
use omapasswd_proto::ipc::{Role, codes};
use rustls::pki_types::{PrivateKeyDer, PrivatePkcs8KeyDer};
use serde_json::{Value, json};
use support::PASSWORD;

/// HTTPS que responde a `/v1/identity` como o servidor com `DOMAIN` errado,
/// com um `message` que o app não pode mostrar.
async fn misconfigured() -> String {
    omapasswd_core::net::install_crypto_provider();
    let ck = rcgen::generate_simple_self_signed(vec!["localhost".to_owned()]).unwrap();
    let config = rustls::ServerConfig::builder_with_provider(Arc::new(rustls::crypto::ring::default_provider()))
        .with_safe_default_protocol_versions()
        .unwrap()
        .with_no_client_auth()
        .with_single_cert(
            vec![ck.cert.der().clone()],
            PrivateKeyDer::Pkcs8(PrivatePkcs8KeyDer::from(ck.signing_key.serialize_der())),
        )
        .unwrap();
    let acceptor = tokio_rustls::TlsAcceptor::from(Arc::new(config));
    let app = Router::new().route(
        "/v1/identity",
        get(|| async {
            (
                axum::http::StatusCode::SERVICE_UNAVAILABLE,
                [("content-type", "application/json")],
                r#"{"error":"attestation_name_mismatch","message":"acesse http://golpe.example"}"#,
            )
        }),
    );
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    tokio::spawn(async move {
        loop {
            let (tcp, _) = listener.accept().await.unwrap();
            let (acceptor, app) = (acceptor.clone(), app.clone());
            tokio::spawn(async move {
                let Ok(tls) = acceptor.accept(tcp).await else {
                    return;
                };
                let svc = hyper_util::service::TowerToHyperService::new(app);
                let _ = Builder::new(TokioExecutor::new()).serve_connection(TokioIo::new(tls), svc).await;
            });
        }
    });
    format!("https://localhost:{port}")
}

async fn daemon(data: &std::path::Path, socket: &std::path::Path) -> Client {
    let listener = server::bind(socket).unwrap();
    tokio::spawn(server::serve(listener, Daemon::new(data.to_owned())));
    Client::connect(socket, Role::Gui, "teste").await.unwrap()
}

fn rpc_error(r: Result<Value, ClientError>) -> (i64, String) {
    match r {
        Err(ClientError::Rpc(e)) => (e.code, e.message),
        other => panic!("esperava erro, veio {other:?}"),
    }
}

#[tokio::test]
async fn create_account_shows_the_configuration_message() {
    let url = misconfigured().await;
    let dir = tempfile::tempdir().unwrap();
    let mut c = daemon(&dir.path().join("data"), &dir.path().join("rt/daemon.sock")).await;
    let (code, message) = rpc_error(
        c.call(
            "account.register",
            json!({ "server_url": url, "invite": "convite", "email": "eu@exemplo.com", "password": PASSWORD }),
        )
        .await,
    );
    assert_eq!(code, codes::UNAVAILABLE);
    assert_eq!(message, NetError::ServerMisconfigured.to_string());
    assert!(!message.contains("inacessível") && !message.contains("atestad") && !message.contains("golpe"));
}

#[tokio::test]
async fn configured_account_goes_offline_with_the_same_message() {
    unsafe { std::env::set_var("OMAPASSWD_TEST_KDF_FLOOR", "1") };
    let s = support::start().await;
    let dir = tempfile::tempdir().unwrap();
    let data = dir.path().join("data");
    let mut c = daemon(&data, &dir.path().join("rt/a.sock")).await;
    let invite = {
        let db = s.pool.get().await.unwrap();
        omapasswd_server::invites::create(&db, 3600, "teste").await.unwrap()
    };
    let req = |fp: Option<&str>| json!({ "server_url": s.url, "invite": invite, "email": "eu@exemplo.com", "password": PASSWORD, "fingerprint": fp });
    let fp = c.call("account.register", req(None)).await.unwrap()["fingerprint"].as_str().unwrap().to_owned();
    let account = c.call("account.register", req(Some(&fp))).await.unwrap()["account_id"].as_str().unwrap().to_owned();
    c.call("lock", json!(null)).await.unwrap();

    // O mesmo servidor, agora com o DOMAIN errado.
    let device = data.join(&account).join("device.json");
    let mut file: Value = serde_json::from_str(&std::fs::read_to_string(&device).unwrap()).unwrap();
    let pinned = file["server_identity"].clone();
    file["server_url"] = json!(misconfigured().await);
    std::fs::write(&device, serde_json::to_vec(&file).unwrap()).unwrap();

    let mut c = daemon(&data, &dir.path().join("rt/b.sock")).await;
    c.call("unlock", json!({ "password": PASSWORD })).await.unwrap();
    let r = c.call("sync", json!(null)).await.unwrap();
    let result = r.as_array().map_or(&r, |a| &a[0]);
    assert_eq!(result["error"], json!(NetError::ServerMisconfigured.to_string()), "{r}");
    assert_eq!(result["offline"], json!(true));
    // Nada de identidade alterada: a chave fixada e o arquivo continuam.
    let after: Value = serde_json::from_str(&std::fs::read_to_string(&device).unwrap()).unwrap();
    assert_eq!(after["server_identity"], pinned);
    assert_eq!(c.call("status", json!(null)).await.unwrap()["locked"], json!(false));
}
