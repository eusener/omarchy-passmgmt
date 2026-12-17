//! Chave de identidade do servidor e atestação do certificado TLS servido.

mod common;

use std::sync::Arc;

use omapasswd_core::crypto::server_identity::{self, IdentityDocument, IdentityError, cert_hash};
use omapasswd_server::identity::{self, Identity, fetch_certificate, load_or_create, now_ms};
use rustls::pki_types::{PrivateKeyDer, PrivatePkcs8KeyDer};

/// Sobe um servidor TLS local (o papel do Caddy) e devolve endereço e certificado.
async fn tls_server() -> (String, Vec<u8>) {
    tls_server_for(&["localhost"]).await
}

/// Como `tls_server`, com um certificado para estes nomes (DNS ou IP).
async fn tls_server_for(names: &[&str]) -> (String, Vec<u8>) {
    let ck = rcgen::generate_simple_self_signed(names.iter().map(|n| (*n).to_owned()).collect::<Vec<_>>()).unwrap();
    let cert_der = ck.cert.der().clone();
    let key = PrivateKeyDer::Pkcs8(PrivatePkcs8KeyDer::from(ck.signing_key.serialize_der()));
    let config = rustls::ServerConfig::builder_with_provider(Arc::new(rustls::crypto::ring::default_provider()))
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
    let r = common::client().get(format!("{}/v1/identity", s.base)).send().await.unwrap();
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
    let doc: IdentityDocument =
        common::client().get(format!("{}/v1/identity", s.base)).send().await.unwrap().json().await.unwrap();
    assert!(server_identity::first_contact(&doc, &cert_hash(b"certificado"), now_ms()).is_ok());
}

#[tokio::test]
async fn key_file_is_private_and_rotation_is_followed_by_clients() {
    use std::os::unix::fs::PermissionsExt;
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("identity.key");
    let (first, rotations) = load_or_create(&path).unwrap();
    assert!(rotations.is_empty());
    assert_eq!(std::fs::metadata(&path).unwrap().permissions().mode() & 0o777, 0o600);
    // Ler de novo devolve a mesma chave.
    assert_eq!(load_or_create(&path).unwrap().0.public_key(), first.public_key());

    identity::rotate(&path).unwrap();
    let (second, rotations) = load_or_create(&path).unwrap();
    assert_ne!(second.public_key(), first.public_key());
    assert_eq!(rotations.len(), 1);

    let id = Identity::new(second, rotations, Some(path.clone()));
    id.observe(b"cert");
    let doc = id.document().unwrap();
    let v = server_identity::verify(&first.public_key(), &doc, &cert_hash(b"cert"), now_ms()).unwrap();
    assert!(v.rotated, "cliente com a chave antiga fixada acompanha a rotação assinada");

    // Sem o arquivo de rotações, a troca vira "identidade alterada".
    let mut no_chain = doc.clone();
    no_chain.rotations.clear();
    assert_eq!(
        server_identity::verify(&first.public_key(), &no_chain, &cert_hash(b"cert"), now_ms()),
        Err(IdentityError::Changed)
    );
}

// ---- Conferência de nome e ritmo do atestador ----

use std::sync::Mutex;
use std::time::Duration;

use omapasswd_server::identity::{AttestIntervals, AttestProblem, CertSource, run_attestor};
use tracing::instrument::WithSubscriber;
use tracing_subscriber::layer::SubscriberExt;

fn rc_cert(names: &[&str]) -> Vec<u8> {
    rcgen::generate_simple_self_signed(names.iter().map(|n| (*n).to_owned()).collect::<Vec<_>>())
        .unwrap()
        .cert
        .der()
        .to_vec()
}

/// Guarda (nível, mensagem) dos eventos de log.
#[derive(Clone, Default)]
struct Captured(Arc<Mutex<Vec<(tracing::Level, String)>>>);

impl Captured {
    fn count(&self, level: tracing::Level, text: &str) -> usize {
        self.0.lock().unwrap().iter().filter(|(l, m)| *l == level && m.contains(text)).count()
    }
}

impl<S: tracing::Subscriber> tracing_subscriber::Layer<S> for Captured {
    fn on_event(&self, event: &tracing::Event<'_>, _: tracing_subscriber::layer::Context<'_, S>) {
        struct V(String);
        impl tracing::field::Visit for V {
            fn record_debug(&mut self, f: &tracing::field::Field, v: &dyn std::fmt::Debug) {
                self.0.push_str(&format!("{}={:?} ", f.name(), v));
            }
        }
        let mut v = V(String::new());
        event.record(&mut v);
        self.0.lock().unwrap().push((*event.metadata().level(), v.0));
    }
}

/// O proxy de mentira: devolve o certificado que o teste puser aqui.
fn controlled(served: Arc<Mutex<Result<Vec<u8>, String>>>) -> CertSource {
    Box::new(move || {
        let r = served.lock().unwrap().clone();
        Box::pin(async move { r })
    })
}

const FAST: AttestIntervals = AttestIntervals {
    ok: Duration::from_secs(3600),
    fast: Duration::from_millis(10),
    slow: Duration::from_millis(30),
    fast_window: Duration::from_millis(100),
};

/// Sobe o atestador com o proxy controlado e a captura de log.
fn start(
    id: &Identity,
    host: &str,
    served: &Arc<Mutex<Result<Vec<u8>, String>>>,
    intervals: AttestIntervals,
) -> (tokio::task::JoinHandle<()>, Captured) {
    let captured = Captured::default();
    let subscriber = tracing_subscriber::registry().with(captured.clone());
    let task = tokio::spawn(
        run_attestor(id.clone(), "proxy:443".into(), host.into(), controlled(served.clone()), intervals)
            .with_subscriber(subscriber),
    );
    (task, captured)
}

async fn until(mut ok: impl FnMut() -> bool) {
    for _ in 0..500 {
        if ok() {
            return;
        }
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    panic!("condição não atingida");
}

#[tokio::test]
async fn name_mismatch_is_recorded_and_cleared_by_observe() {
    let id = Identity::ephemeral();
    id.record_problem(AttestProblem::NameMismatch {
        requested: "castilho.dev.br".into(),
        subject: "CN=TRAEFIK DEFAULT CERT".into(),
        sans: vec![],
        sha256: "00".into(),
    });
    assert!(id.document().is_none());
    assert!(
        matches!(id.problem(), Some(AttestProblem::NameMismatch { requested, .. }) if requested == "castilho.dev.br")
    );
    id.observe(b"cert");
    assert!(id.problem().is_none());
    assert!(id.document().is_some());
}

#[tokio::test]
async fn default_certificate_is_refused_until_the_domain_certificate_is_served() {
    let id = Identity::ephemeral();
    let traefik_default = rc_cert(&["TRAEFIK DEFAULT CERT"]);
    let lets_encrypt = rc_cert(&["passwd.castilho.dev.br"]);
    let served = Arc::new(Mutex::new(Ok(traefik_default.clone())));
    let (task, log) = start(&id, "passwd.castilho.dev.br", &served, FAST);

    until(|| id.problem().is_some()).await;
    assert!(id.document().is_none(), "o certificado padrão não é atestado");
    // Muitas leituras com o mesmo problema: um erro só no log.
    tokio::time::sleep(Duration::from_millis(250)).await;
    assert_eq!(log.count(tracing::Level::ERROR, "não vale para passwd.castilho.dev.br"), 1);
    assert!(log.count(tracing::Level::DEBUG, "não vale") >= 2, "as repetições vão para debug");

    // O Let's Encrypt emitiu: atestado na leitura seguinte (dentro de `slow`).
    *served.lock().unwrap() = Ok(lets_encrypt.clone());
    until(|| id.document().is_some()).await;
    let doc = id.document().unwrap();
    assert!(server_identity::first_contact(&doc, &cert_hash(&lets_encrypt), now_ms()).is_ok());
    assert!(server_identity::first_contact(&doc, &cert_hash(&traefik_default), now_ms()).is_err());
    assert!(id.problem().is_none());
    until(|| log.count(tracing::Level::INFO, "restabelecida") == 1).await;
    task.abort();
}

#[tokio::test]
async fn divergence_after_a_valid_attestation_keeps_it_and_retries_fast() {
    let id = Identity::ephemeral();
    let good = rc_cert(&["senhas.exemplo.com"]);
    let served = Arc::new(Mutex::new(Ok(good.clone())));
    // `ok` curto aqui só para a segunda leitura acontecer no teste.
    let intervals = AttestIntervals { ok: Duration::from_millis(50), ..FAST };
    let reads = Arc::new(Mutex::new(0usize));
    let source: CertSource = {
        let (served, reads) = (served.clone(), reads.clone());
        Box::new(move || {
            *reads.lock().unwrap() += 1;
            let r = served.lock().unwrap().clone();
            Box::pin(async move { r })
        })
    };
    let task =
        tokio::spawn(run_attestor(id.clone(), "proxy:443".into(), "senhas.exemplo.com".into(), source, intervals));
    until(|| id.document().is_some()).await;

    *served.lock().unwrap() = Ok(rc_cert(&["outro.exemplo.com"]));
    until(|| id.problem().is_some()).await;
    let doc = id.document().expect("a atestação válida continua publicada");
    assert_eq!(doc.attestation.cert_sha256.len(), 1);
    assert!(server_identity::first_contact(&doc, &cert_hash(&good), now_ms()).is_ok());
    // Ritmo rápido: várias leituras em pouco tempo (o `ok` seria 50 ms).
    let before = *reads.lock().unwrap();
    tokio::time::sleep(Duration::from_millis(60)).await;
    assert!(*reads.lock().unwrap() - before >= 3, "sem atestar, lê de novo no ritmo rápido");
    task.abort();
}

#[tokio::test]
async fn unreachable_proxy_is_a_pending_problem_and_slows_down_after_the_window() {
    let id = Identity::ephemeral();
    let served = Arc::new(Mutex::new(Err("conexão recusada".to_owned())));
    let (task, log) = start(&id, "senhas.exemplo.com", &served, FAST);
    until(|| matches!(id.problem(), Some(AttestProblem::Unreachable { .. }))).await;
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert_eq!(log.count(tracing::Level::ERROR, "proxy:443"), 1);
    task.abort();
}

#[tokio::test]
async fn real_tls_with_ip_san_and_wildcard() {
    // SAN de IP com PUBLIC_URL por IP: sem SNI, conferido pelo IP.
    let (addr, served) = tls_server_for(&["127.0.0.1"]).await;
    let host = identity::public_host("https://127.0.0.1").unwrap();
    let der = fetch_certificate(&addr, &host).await.unwrap();
    assert_eq!(der, served);
    assert!(identity::cert_valid_for(&der, &identity::server_name(&host).unwrap()).is_ok());

    // Curinga vale para o subdomínio, e o laço atesta.
    let (addr, served) = tls_server_for(&["*.castilho.dev.br"]).await;
    let id = Identity::ephemeral();
    let source: CertSource = {
        let addr = addr.clone();
        Box::new(move || {
            let addr = addr.clone();
            Box::pin(async move { fetch_certificate(&addr, "passwd.castilho.dev.br").await })
        })
    };
    let task = tokio::spawn(run_attestor(id.clone(), addr, "passwd.castilho.dev.br".into(), source, FAST));
    until(|| id.document().is_some()).await;
    assert!(server_identity::first_contact(&id.document().unwrap(), &cert_hash(&served), now_ms()).is_ok());
    task.abort();
}

#[tokio::test]
async fn identity_endpoint_explains_the_503() {
    let id = Identity::ephemeral();
    let s = common::start_with({
        let id = id.clone();
        move |mut st| {
            st.identity = id;
            st
        }
    })
    .await;
    let get = || async {
        let r = common::client().get(format!("{}/v1/identity", s.base)).send().await.unwrap();
        let status = r.status().as_u16();
        (status, r.text().await.unwrap())
    };
    let error_code = |body: &str| serde_json::from_str::<omapasswd_proto::api::ErrorBody>(body).unwrap().error;

    // Nada lido ainda.
    let (status, body) = get().await;
    assert_eq!((status, error_code(&body).as_str()), (503, "attestation_pending"));

    // Proxy inacessível continua "pendente".
    id.record_problem(AttestProblem::Unreachable { addr: "proxy:443".into(), error: "recusada".into() });
    let (status, body) = get().await;
    assert_eq!((status, error_code(&body).as_str()), (503, "attestation_pending"));

    // Nome divergente, sem dados do certificado no corpo.
    id.record_problem(AttestProblem::NameMismatch {
        requested: "castilho.dev.br".into(),
        subject: "CN=TRAEFIK DEFAULT CERT".into(),
        sans: vec![],
        sha256: "2fba".into(),
    });
    let (status, body) = get().await;
    assert_eq!((status, error_code(&body).as_str()), (503, "attestation_name_mismatch"));
    assert!(!body.contains("TRAEFIK") && !body.contains("castilho"), "{body}");

    // Atestação válida e um problema depois: o documento continua servido.
    id.observe(b"cert");
    id.record_problem(AttestProblem::NameMismatch {
        requested: "castilho.dev.br".into(),
        subject: "CN=outro".into(),
        sans: vec![],
        sha256: "00".into(),
    });
    let (status, _) = get().await;
    assert_eq!(status, 200);
}

/// Roda `omapasswd-server admin identity check` com estas variáveis.
async fn check_cli(public_url: Option<&str>, addr: Option<&str>) -> (i32, String) {
    let mut cmd = tokio::process::Command::new(env!("CARGO_BIN_EXE_omapasswd-server"));
    cmd.args(["admin", "identity", "check"]).env_remove("PUBLIC_URL").env_remove("ATTEST_TLS_ADDR");
    if let Some(u) = public_url {
        cmd.env("PUBLIC_URL", u);
    }
    if let Some(a) = addr {
        cmd.env("ATTEST_TLS_ADDR", a);
    }
    let out = cmd.output().await.unwrap();
    (out.status.code().unwrap(), String::from_utf8_lossy(&out.stdout).into_owned())
}

#[tokio::test]
async fn admin_identity_check_reports_the_certificate_and_exit_code() {
    let (addr, served) = tls_server_for(&["passwd.castilho.dev.br"]).await;

    let (code, out) = check_cli(Some("https://passwd.castilho.dev.br"), Some(&addr)).await;
    assert_eq!(code, 0, "{out}");
    assert!(out.contains("vale para passwd.castilho.dev.br"), "{out}");
    assert!(out.contains(&hex::encode(cert_hash(&served))), "{out}");

    // O caso do DOMAIN errado.
    let (code, out) = check_cli(Some("https://castilho.dev.br"), Some(&addr)).await;
    assert_eq!(code, 1, "{out}");
    assert!(out.contains("NÃO vale para castilho.dev.br") && out.contains("DOMAIN"), "{out}");
    assert!(out.contains("passwd.castilho.dev.br"), "mostra os SANs recebidos: {out}");

    // Porta fechada.
    let closed = {
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        l.local_addr().unwrap().to_string()
    };
    let (code, out) = check_cli(Some("https://passwd.castilho.dev.br"), Some(&closed)).await;
    assert_eq!(code, 2, "{out}");
    assert!(out.contains(&closed), "{out}");

    // Sem ATTEST_TLS_ADDR (e sem PUBLIC_URL).
    let (code, out) = check_cli(Some("https://passwd.castilho.dev.br"), None).await;
    assert_eq!(code, 2);
    assert!(out.contains("ATTEST_TLS_ADDR"), "{out}");
    let (code, out) = check_cli(None, Some(&addr)).await;
    assert_eq!(code, 2);
    assert!(out.contains("PUBLIC_URL"), "{out}");
}
