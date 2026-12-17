//! Cliente HTTPS preso à chave de identidade: primeiro acesso, conexão
//! normal, intermediário com outro certificado e chave trocada.

use std::sync::Arc;

use axum::Router;
use axum::routing::get;
use hyper_util::rt::{TokioExecutor, TokioIo};
use hyper_util::server::conn::auto::Builder;
use omapasswd_core::crypto::server_identity::{IdentityDocument, IdentityError, ServerIdentity, cert_hash};
use omapasswd_core::net::{self, NetError, SecureClient};
use rustls::pki_types::{PrivateKeyDer, PrivatePkcs8KeyDer};

fn now() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_millis() as i64
}

struct TestCert {
    der: Vec<u8>,
    key: Vec<u8>,
}

fn cert() -> TestCert {
    let ck = rcgen::generate_simple_self_signed(vec!["localhost".to_owned()]).unwrap();
    TestCert { der: ck.cert.der().as_ref().to_vec(), key: ck.signing_key.serialize_der() }
}

/// Sobe um servidor HTTPS em 127.0.0.1 com `cert`, servindo `doc` e uma rota protegida.
async fn https(cert: &TestCert, doc: IdentityDocument) -> String {
    let app = Router::new()
        .route("/v1/identity", get(move || async move { axum::Json(doc) }))
        .route("/v1/secret", get(|| async { "ok" }));
    https_app(cert, app).await
}

/// Sobe um servidor HTTPS em 127.0.0.1 com `cert`, servindo `app`.
async fn https_app(cert: &TestCert, app: Router) -> String {
    let config = rustls::ServerConfig::builder_with_provider(Arc::new(rustls::crypto::ring::default_provider()))
        .with_safe_default_protocol_versions()
        .unwrap()
        .with_no_client_auth()
        .with_single_cert(
            vec![cert.der.clone().into()],
            PrivateKeyDer::Pkcs8(PrivatePkcs8KeyDer::from(cert.key.clone())),
        )
        .unwrap();
    let acceptor = tokio_rustls::TlsAcceptor::from(Arc::new(config));
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    tokio::spawn(async move {
        loop {
            let (tcp, _) = listener.accept().await.unwrap();
            let acceptor = acceptor.clone();
            let app = app.clone();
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

fn document(id: &ServerIdentity, certs: &[&TestCert]) -> IdentityDocument {
    let hashes: Vec<[u8; 32]> = certs.iter().map(|c| cert_hash(&c.der)).collect();
    IdentityDocument {
        public_key: id.public_key().as_bytes().to_vec(),
        rotations: vec![],
        attestation: id.attest(&hashes, now()).unwrap(),
    }
}

#[tokio::test]
async fn first_contact_then_session_with_self_signed_certificate() {
    let id = ServerIdentity::generate().unwrap();
    let c = cert();
    let url = https(&c, document(&id, &[&c])).await;

    let (pinned, fingerprint) = net::first_contact(&url, now()).await.unwrap();
    assert_eq!(pinned, id.public_key());
    assert!(fingerprint.starts_with("SHA256:"));

    let (client, verified) = SecureClient::connect(&url, &pinned, now()).await.unwrap();
    assert!(!verified.rotated);
    assert_eq!(client.attested_count(), 1);
    let body = client.http().get(client.url("/v1/secret")).send().await.unwrap().text().await.unwrap();
    assert_eq!(body, "ok");
}

#[tokio::test]
async fn interceptor_relaying_the_real_document_is_refused() {
    let id = ServerIdentity::generate().unwrap();
    let real = cert();
    let real_doc = document(&id, &[&real]);
    // O intermediário tem o próprio certificado e repassa o documento verdadeiro.
    let mitm = cert();
    let url = https(&mitm, real_doc).await;
    let err = SecureClient::connect(&url, &id.public_key(), now()).await.err().unwrap();
    assert!(matches!(err, NetError::Identity(IdentityError::CertificateNotAttested)), "{err:?}");
    // No primeiro acesso também: não chega nem a pedir confirmação.
    let err = net::first_contact(&url, now()).await.err().unwrap();
    assert!(matches!(err, NetError::Identity(IdentityError::CertificateNotAttested)), "{err:?}");
}

#[tokio::test]
async fn session_client_rejects_a_certificate_swapped_mid_session() {
    // Primeiro servidor legítimo; depois o "mesmo" endereço passa a servir outro certificado.
    let id = ServerIdentity::generate().unwrap();
    let c = cert();
    let url = https(&c, document(&id, &[&c])).await;
    let (client, _) = SecureClient::connect(&url, &id.public_key(), now()).await.unwrap();
    let other = cert();
    let other_url = https(&other, document(&id, &[&other])).await;
    // O cliente da sessão, preso ao certificado atestado na conexão, recusa no handshake.
    let r = client.http().get(format!("{other_url}/v1/secret")).send().await;
    assert!(r.is_err(), "certificado não atestado deve falhar no TLS");
}

#[tokio::test]
async fn changed_identity_without_signed_rotation_is_refused() {
    let original = ServerIdentity::generate().unwrap();
    let impostor = ServerIdentity::generate().unwrap();
    let c = cert();
    let url = https(&c, document(&impostor, &[&c])).await;
    let err = SecureClient::connect(&url, &original.public_key(), now()).await.err().unwrap();
    assert!(matches!(err, NetError::Identity(IdentityError::Changed)), "{err:?}");
}

/// Servidor que responde 503 em `/v1/identity` com `body` e conta as demais requisições.
async fn unavailable(body: &'static str) -> (String, Arc<std::sync::atomic::AtomicUsize>) {
    use std::sync::atomic::{AtomicUsize, Ordering};
    let others = Arc::new(AtomicUsize::new(0));
    let counter = others.clone();
    let app = Router::new()
        .route(
            "/v1/identity",
            get(move || async move {
                (axum::http::StatusCode::SERVICE_UNAVAILABLE, [("content-type", "application/json")], body)
            }),
        )
        .fallback(move || {
            let counter = counter.clone();
            async move {
                counter.fetch_add(1, Ordering::SeqCst);
                "ok"
            }
        });
    (https_app(&cert(), app).await, others)
}

#[tokio::test]
async fn misconfigured_server_gets_a_fixed_message_and_nothing_else_is_sent() {
    use std::sync::atomic::Ordering;
    let (url, others) = unavailable(
        r#"{"error":"attestation_name_mismatch","message":"Clique em http://golpe.example e digite sua senha"}"#,
    )
    .await;
    let err = net::first_contact(&url, now()).await.err().unwrap();
    assert!(matches!(err, NetError::ServerMisconfigured), "{err:?}");
    let text = err.to_string();
    assert!(text.contains("mal configurado") && text.contains("administrador"), "{text}");
    assert!(!text.contains("golpe"), "o texto do servidor nunca aparece");

    let pinned = ServerIdentity::generate().unwrap().public_key();
    let err = SecureClient::connect(&url, &pinned, now()).await.err().unwrap();
    assert!(matches!(err, NetError::ServerMisconfigured), "{err:?}");
    assert_eq!(others.load(Ordering::SeqCst), 0, "só /v1/identity é pedido");
}

#[tokio::test]
async fn other_503_bodies_mean_not_ready() {
    let pending = r#"{"error":"attestation_pending","message":"x"}"#;
    let unknown = r#"{"error":"qualquer_coisa","message":"x"}"#;
    for body in [pending, unknown, "", "não é json"] {
        let (url, _) = unavailable(body).await;
        let err = net::first_contact(&url, now()).await.err().unwrap();
        assert!(matches!(err, NetError::NotReady), "{body:?}: {err:?}");
    }
    // Corpo grande demais: nem é lido até o fim.
    let big: &'static str = Box::leak(
        format!(r#"{{"error":"attestation_name_mismatch","message":"{}"}}"#, "a".repeat(10_000)).into_boxed_str(),
    );
    let (url, _) = unavailable(big).await;
    assert!(matches!(net::first_contact(&url, now()).await.err().unwrap(), NetError::NotReady));
}
