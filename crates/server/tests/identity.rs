//! Chave de identidade do servidor e atestação do certificado TLS servido.

mod common;

use std::sync::Arc;

use omapasswd_core::crypto::server_identity::{self, IdentityDocument, IdentityError, cert_hash};
use omapasswd_server::identity::{self, Identity, fetch_certificate, load_or_create, now_ms};
use rustls::pki_types::{PrivateKeyDer, PrivatePkcs8KeyDer};

/// Sobe um servidor TLS local (o papel do Caddy) e devolve endereço e certificado.
async fn tls_server() -> (String, Vec<u8>) {
    let ck = rcgen::generate_simple_self_signed(vec!["localhost".to_owned()]).unwrap();
    let cert_der = ck.cert.der().clone();
    let key = PrivateKeyDer::Pkcs8(PrivatePkcs8KeyDer::from(ck.signing_key.serialize_der()));
    let config = rustls::ServerConfig::builder_with_provider(Arc::new(
        rustls::crypto::ring::default_provider(),
    ))
    .with_safe_default_protocol_versions()
    .unwrap()
    .with_no_client_auth()
    .with_single_cert(vec![cert_der.clone()], key)
    .unwrap();
    let acceptor = tokio_rustls::TlsAcceptor::from(Arc::new(config));
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap().to_string();
    tokio::spawn(async move {
        loop {
            let (tcp, _) = listener.accept().await.unwrap();
            let acceptor = acceptor.clone();
            tokio::spawn(async move {
                let _ = acceptor.accept(tcp).await;
            });
        }
    });
    (addr, cert_der.as_ref().to_vec())
}

#[tokio::test]
async fn attests_the_certificate_the_proxy_serves() {
    let (addr, served) = tls_server().await;
    let fetched = fetch_certificate(&addr, "localhost").await.unwrap();
    assert_eq!(fetched, served);

    let id = Identity::ephemeral();
    id.observe(&fetched);
    let doc = id.document().unwrap();
    let observed = cert_hash(&served);
    let (pinned, fp) = server_identity::first_contact(&doc, &observed, now_ms()).unwrap();
    assert_eq!(fp, id.fingerprint());
    assert!(server_identity::verify(&pinned, &doc, &observed, now_ms()).is_ok());
    // Um intermediário com o próprio certificado não aparece na atestação.
    let (_, other) = tls_server().await;
    assert_eq!(
        server_identity::verify(&pinned, &doc, &cert_hash(&other), now_ms()),
        Err(IdentityError::CertificateNotAttested)
    );
}

#[tokio::test]
async fn identity_endpoint_serves_the_document_once_attested() {
    let s = common::start_with(|st| st).await;
    let r = common::client()
        .get(format!("{}/v1/identity", s.base))
        .send()
        .await
        .unwrap();
    assert_eq!(r.status(), 503, "sem atestação ainda");

    let id = Identity::ephemeral();
    let s = common::start_with({
        let id = id.clone();
        move |mut st| {
            st.identity = id;
            st
        }
    })
    .await;
    id.observe(b"certificado");
    let doc: IdentityDocument = common::client()
        .get(format!("{}/v1/identity", s.base))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert!(server_identity::first_contact(&doc, &cert_hash(b"certificado"), now_ms()).is_ok());
}

#[tokio::test]
async fn key_file_is_private_and_rotation_is_followed_by_clients() {
    use std::os::unix::fs::PermissionsExt;
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("identity.key");
    let (first, rotations) = load_or_create(&path).unwrap();
    assert!(rotations.is_empty());
    assert_eq!(
        std::fs::metadata(&path).unwrap().permissions().mode() & 0o777,
        0o600
    );
    // Ler de novo devolve a mesma chave.
    assert_eq!(
        load_or_create(&path).unwrap().0.public_key(),
        first.public_key()
    );

    identity::rotate(&path).unwrap();
    let (second, rotations) = load_or_create(&path).unwrap();
    assert_ne!(second.public_key(), first.public_key());
    assert_eq!(rotations.len(), 1);

    let id = Identity::new(second, rotations, Some(path.clone()));
    id.observe(b"cert");
    let doc = id.document().unwrap();
    let v =
        server_identity::verify(&first.public_key(), &doc, &cert_hash(b"cert"), now_ms()).unwrap();
    assert!(
        v.rotated,
        "cliente com a chave antiga fixada acompanha a rotação assinada"
    );

    // Sem o arquivo de rotações, a troca vira "identidade alterada".
    let mut no_chain = doc.clone();
    no_chain.rotations.clear();
    assert_eq!(
        server_identity::verify(
            &first.public_key(),
            &no_chain,
            &cert_hash(b"cert"),
            now_ms()
        ),
        Err(IdentityError::Changed)
    );
}
