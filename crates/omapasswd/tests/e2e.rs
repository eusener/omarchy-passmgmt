//! Ponta a ponta contra o servidor do `deploy/compose.yaml` (Caddy com TLS,
//! servidor, PostgreSQL), com dois clientes (daemons com o sync em segundo
//! plano) e uma segunda conta. Roda pelo `tests/e2e.sh`, que sobe o compose e
//! passa a URL e os convites:
//!
//!     OMAPASSWD_E2E_URL=https://localhost:18443 OMAPASSWD_E2E_INVITES=c1,c2 \
//!         cargo test -p omapasswd --test e2e -- --ignored --nocapture

use std::sync::Arc;
use std::time::{Duration, Instant};

use omapasswd::client::Client;
use omapasswd::daemon::{server, session::Daemon, syncloop};
use omapasswd_proto::ipc::Role;
use serde_json::{Value, json};
use tokio::task::JoinHandle;

const PASSWORD: &str = "senha mestra do teste de ponta a ponta";

fn env(key: &str) -> String {
    std::env::var(key).unwrap_or_else(|_| panic!("{key} não definido: rode pelo tests/e2e.sh"))
}

struct Node {
    _dir: tempfile::TempDir,
    c: Client,
    sync: JoinHandle<()>,
    daemon: Daemon,
}

async fn node(name: &str) -> Node {
    let dir = tempfile::tempdir().unwrap();
    let socket = dir.path().join("rt/daemon.sock");
    let daemon = Daemon::new(dir.path().join("data"));
    tokio::spawn(server::serve(server::bind(&socket).unwrap(), daemon.clone()));
    let c = Client::connect(&socket, Role::Gui, name).await.unwrap();
    let sync = tokio::spawn(syncloop::run(daemon.clone(), Duration::from_secs(120)));
    Node { _dir: dir, c, sync, daemon }
}

impl Node {
    /// Para o sync em segundo plano (o dispositivo "fica offline").
    fn offline(&mut self) {
        self.sync.abort();
    }
    fn online(&mut self) {
        self.sync = tokio::spawn(syncloop::run(self.daemon.clone(), Duration::from_secs(120)));
    }
}

async fn register(n: &mut Node, url: &str, invite: &str, email: &str) {
    let req = |fp: Option<&str>| json!({ "server_url": url, "invite": invite, "email": email, "password": PASSWORD, "fingerprint": fp, "device_name": "desktop" });
    let first = n.c.call("account.register", req(None)).await.unwrap();
    let fp = first["fingerprint"].as_str().expect("primeiro acesso pede a impressão digital").to_owned();
    n.c.call("account.register", req(Some(&fp))).await.unwrap();
    n.c.call("sync", json!(null)).await.unwrap();
}

async fn titles(c: &mut Client) -> Vec<String> {
    c.call("list", json!(null))
        .await
        .unwrap()
        .as_array()
        .unwrap()
        .iter()
        .map(|i| i["title"].as_str().unwrap().to_owned())
        .collect()
}

async fn wait_for(c: &mut Client, title: &str, present: bool, limit: Duration) -> Duration {
    let start = Instant::now();
    while titles(c).await.iter().any(|t| t == title) != present {
        assert!(start.elapsed() < limit, "{title}: esperado {present} em {limit:?}");
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    start.elapsed()
}

fn vault_named(vaults: &Value, name: &str) -> Option<String> {
    vaults
        .as_array()
        .unwrap()
        .iter()
        .find(|v| v["name"] == json!(name))
        .map(|v| v["vault_id"].as_str().unwrap().to_owned())
}

/// O grupo de troca de chaves que o Caddy negocia com o cliente.
fn negotiated_group(url: &str) -> rustls::NamedGroup {
    use rustls::client::danger::{HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier};
    use rustls::pki_types::{CertificateDer, ServerName, UnixTime};
    #[derive(Debug)]
    struct Any(Arc<rustls::crypto::CryptoProvider>);
    impl ServerCertVerifier for Any {
        fn verify_server_cert(
            &self,
            _: &CertificateDer<'_>,
            _: &[CertificateDer<'_>],
            _: &ServerName<'_>,
            _: &[u8],
            _: UnixTime,
        ) -> Result<ServerCertVerified, rustls::Error> {
            Ok(ServerCertVerified::assertion())
        }
        fn verify_tls12_signature(
            &self,
            m: &[u8],
            c: &CertificateDer<'_>,
            d: &rustls::DigitallySignedStruct,
        ) -> Result<HandshakeSignatureValid, rustls::Error> {
            rustls::crypto::verify_tls12_signature(m, c, d, &self.0.signature_verification_algorithms)
        }
        fn verify_tls13_signature(
            &self,
            m: &[u8],
            c: &CertificateDer<'_>,
            d: &rustls::DigitallySignedStruct,
        ) -> Result<HandshakeSignatureValid, rustls::Error> {
            rustls::crypto::verify_tls13_signature(m, c, d, &self.0.signature_verification_algorithms)
        }
        fn supported_verify_schemes(&self) -> Vec<rustls::SignatureScheme> {
            self.0.signature_verification_algorithms.supported_schemes()
        }
    }
    let provider = omapasswd_core::crypto::tls_pq::provider_arc();
    let config = rustls::ClientConfig::builder_with_provider(provider.clone())
        .with_safe_default_protocol_versions()
        .unwrap()
        .dangerous()
        .with_custom_certificate_verifier(Arc::new(Any(provider)))
        .with_no_client_auth();
    let hostport = url.trim_start_matches("https://");
    let host = hostport.split(':').next().unwrap().to_owned();
    let mut conn = rustls::ClientConnection::new(Arc::new(config), ServerName::try_from(host).unwrap()).unwrap();
    let mut tcp = std::net::TcpStream::connect(hostport).unwrap();
    while conn.is_handshaking() {
        conn.complete_io(&mut tcp).unwrap();
    }
    conn.negotiated_key_exchange_group().unwrap().name()
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "precisa do compose: rode tests/e2e.sh"]
async fn two_clients_and_a_server_in_compose() {
    let url = env("OMAPASSWD_E2E_URL");
    let invites: Vec<String> = env("OMAPASSWD_E2E_INVITES").split(',').map(str::to_owned).collect();

    // TLS do Caddy: troca de chaves híbrida pós-quântica.
    assert_eq!(negotiated_group(&url), rustls::NamedGroup::X25519MLKEM768);
    eprintln!("TLS: X25519MLKEM768");

    // 1. Cadastro por convite, com a impressão digital do servidor conferida.
    let mut desktop = node("desktop").await;
    register(&mut desktop, &url, &invites[0], "ana@exemplo.com").await;
    eprintln!("cadastro: ok");

    // 2. Pareamento por QR: o notebook entra só com a senha mestra.
    let qr = desktop.c.call("pair.start", json!({})).await.unwrap()["qr"].as_str().unwrap().to_owned();
    let mut laptop = node("notebook").await;
    let joined = laptop.c.call("pair.join", json!({ "qr": qr })).await.unwrap();
    laptop
        .c
        .call("account.add", json!({ "pairing": joined["pairing"], "password": PASSWORD, "device_name": "notebook" }))
        .await
        .unwrap();
    laptop.c.call("sync", json!(null)).await.unwrap();
    eprintln!("pareamento por QR: ok");

    // 3. Item criado num cliente aparece no outro em menos de 10 s, sem sync manual.
    let personal = desktop.c.call("vaults", json!(null)).await.unwrap()[0]["vault_id"].clone();
    tokio::time::sleep(Duration::from_secs(1)).await;
    let login = json!({ "title": "GitHub", "data": { "type": "login", "username": "ana", "password": "primeira-senha-1",
                        "urls": [{ "url": "https://github.com" }] } });
    let gh = desktop.c.call("item.save", json!({ "vault": personal, "item": login })).await.unwrap()["id"].clone();
    let took = wait_for(&mut laptop.c, "GitHub", true, Duration::from_secs(10)).await;
    eprintln!("item no outro cliente em {took:?}");

    // 4. Conflito offline: os dois editam o mesmo item sem rede e depois sincronizam.
    desktop.offline();
    laptop.offline();
    let mut on_desktop =
        desktop.c.call("get", json!({ "vault": personal, "item": gh, "reveal": true })).await.unwrap()["item"].clone();
    let mut on_laptop =
        laptop.c.call("get", json!({ "vault": personal, "item": gh, "reveal": true })).await.unwrap()["item"].clone();
    on_desktop["data"]["password"] = json!("senha-trocada-no-desktop");
    on_laptop["notes"] = json!("anotado no notebook");
    desktop.c.call("item.save", json!({ "vault": personal, "item": on_desktop })).await.unwrap();
    laptop.c.call("item.save", json!({ "vault": personal, "item": on_laptop })).await.unwrap();
    desktop.c.call("sync", json!(null)).await.unwrap();
    laptop.c.call("sync", json!(null)).await.unwrap();
    desktop.c.call("sync", json!(null)).await.unwrap();
    for c in [&mut desktop.c, &mut laptop.c] {
        let item =
            c.call("get", json!({ "vault": personal, "item": gh, "reveal": true })).await.unwrap()["item"].clone();
        assert_eq!(item["data"]["password"], json!("senha-trocada-no-desktop"));
        assert_eq!(item["notes"], json!("anotado no notebook"));
    }
    desktop.online();
    laptop.online();
    eprintln!("conflito offline: as duas edições preservadas nos dois clientes");

    // 5. Compartilhamento com outra conta e remoção do membro.
    let mut bia = node("bia").await;
    register(&mut bia, &url, &invites[1], "bia@exemplo.com").await;
    let family = desktop.c.call("vault.create", json!({ "name": "Família" })).await.unwrap()["vault_id"]
        .as_str()
        .unwrap()
        .to_owned();
    desktop.c.call("sync", json!(null)).await.unwrap();
    let fp = desktop.c.call("vault.share", json!({ "vault": family, "email": "bia@exemplo.com" })).await.unwrap()["fingerprint"].clone();
    desktop
        .c
        .call(
            "vault.share",
            json!({ "vault": family, "email": "bia@exemplo.com", "permission": "write", "fingerprint": fp }),
        )
        .await
        .unwrap();
    let note = json!({ "title": "Senha do portão", "notes": "1234#", "data": { "type": "secure_note" } });
    desktop.c.call("item.save", json!({ "vault": family, "item": note })).await.unwrap();
    desktop.c.call("sync", json!(null)).await.unwrap();
    bia.c.call("sync", json!(null)).await.unwrap();
    let ana_fp = bia.c.call("shares.pending", json!(null)).await.unwrap()[0]["fingerprint"].clone();
    bia.c.call("shares.accept", json!({ "vault_id": family, "fingerprint": ana_fp })).await.unwrap();
    wait_for(&mut bia.c, "Senha do portão", true, Duration::from_secs(10)).await;
    // O notebook da Ana também vê o cofre novo.
    wait_for(&mut laptop.c, "Senha do portão", true, Duration::from_secs(10)).await;
    let members = desktop.c.call("vault.members", json!({ "vault": family })).await.unwrap();
    let bia_id = members["members"]
        .as_array()
        .unwrap()
        .iter()
        .find(|m| m["email"] == json!("bia@exemplo.com"))
        .unwrap()["account_id"]
        .clone();
    desktop.c.call("vault.remove_member", json!({ "vault": family, "account_id": bia_id })).await.unwrap();
    bia.c.call("sync", json!(null)).await.unwrap();
    assert!(vault_named(&bia.c.call("vaults", json!(null)).await.unwrap(), "Família").is_none());
    assert!(!titles(&mut bia.c).await.iter().any(|t| t == "Senha do portão"));
    eprintln!("compartilhamento e remoção de membro: ok");

    // 6. Dispositivo revogado: o notebook não sincroniza mais nem recebe novidades.
    let devices = desktop.c.call("devices", json!({})).await.unwrap();
    let nb = devices.as_array().unwrap().iter().find(|d| d["name"] == json!("notebook")).unwrap()["device_id"].clone();
    desktop.c.call("device.revoke", json!({ "device_id": nb })).await.unwrap();
    let after = json!({ "title": "Depois da revogação", "data": { "type": "secure_note" } });
    desktop.c.call("item.save", json!({ "vault": personal, "item": after })).await.unwrap();
    desktop.c.call("sync", json!(null)).await.unwrap();
    let r = laptop.c.call("sync", json!(null)).await.unwrap();
    assert!(r[0].get("error").is_some(), "o dispositivo revogado ainda sincroniza: {r}");
    assert!(!titles(&mut laptop.c).await.iter().any(|t| t == "Depois da revogação"));
    eprintln!("dispositivo revogado: recusado ({})", r[0]["error"]);
}

/// Carga da spec server-deploy: três anexos do tamanho máximo e dez logins ao
/// mesmo tempo, e depois três downloads em paralelo. O `tests/e2e-dokploy.sh`
/// confere em seguida que o contêiner não estourou a memória nem reiniciou.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "precisa do compose do Dokploy: rode tests/e2e-dokploy.sh"]
async fn large_attachments_and_logins_at_once() {
    use omapasswd_core::crypto::{account, kdf::KdfParams};
    use omapasswd_proto::api::{DeviceInfo, KdfParamsDto, LoginRequest, NewVault, RegisterRequest, SessionResponse};
    /// O maior corpo que o servidor aceita: 50 MiB e a sobra da cifra.
    const BODY: usize = 50 * 1024 * 1024 + 4096;

    let url = env("OMAPASSWD_E2E_URL");
    omapasswd_core::net::install_crypto_provider();
    let http = reqwest::Client::builder().danger_accept_invalid_certs(true).build().unwrap();
    let device = |name: String| DeviceInfo { name, kind: "desktop".into() };

    let account_id = account::new_id().unwrap();
    let new = account::create_account(&account_id, &secrecy::SecretString::from(PASSWORD), KdfParams::FLOOR).unwrap();
    let p = new.record.kdf_params;
    let register = RegisterRequest {
        invite: env("OMAPASSWD_E2E_LOAD_INVITE"),
        account_id,
        email: "carga@exemplo.com".into(),
        kdf_salt: new.record.kdf_salt.0.to_vec(),
        kdf_params: KdfParamsDto { memory_kib: p.memory_kib, iterations: p.iterations, parallelism: p.parallelism },
        auth_secret: new.auth.expose().to_vec(),
        key_record: serde_json::to_vec(&new.record).unwrap(),
        personal_vault: NewVault {
            vault_id: new.personal_vault.vault_id.clone(),
            genesis: serde_json::to_vec(&new.personal_vault.genesis).unwrap(),
            grant: serde_json::to_vec(&new.personal_vault.grant).unwrap(),
        },
        device: device("carga".into()),
    };
    let r = http.post(format!("{url}/v1/accounts")).json(&register).send().await.unwrap();
    assert_eq!(r.status(), 200, "{}", r.text().await.unwrap());
    let token = r.json::<SessionResponse>().await.unwrap().session_token;
    let attachment =
        |i: usize| format!("{url}/v1/vaults/{}/attachments/{}", new.personal_vault.vault_id, i.to_string().repeat(32));

    let start = Instant::now();
    let mut requests = tokio::task::JoinSet::new();
    for i in 0..3 {
        let put = http.put(attachment(i)).bearer_auth(&token).body(vec![i as u8; BODY]);
        requests.spawn(async move { (format!("anexo {i}"), 201, put.send().await.unwrap().status().as_u16()) });
    }
    for i in 0..10 {
        let login = LoginRequest {
            email: "carga@exemplo.com".into(),
            auth_secret: new.auth.expose().to_vec(),
            device: device(format!("carga {i}")),
            second_factor: None,
        };
        let post = http.post(format!("{url}/v1/login")).json(&login);
        requests.spawn(async move { (format!("login {i}"), 200, post.send().await.unwrap().status().as_u16()) });
    }
    while let Some(done) = requests.join_next().await {
        let (what, expected, got) = done.unwrap();
        assert_eq!(got, expected, "{what}");
    }
    eprintln!("três anexos de 50 MiB e dez logins juntos: ok em {:?}", start.elapsed());

    let start = Instant::now();
    let mut downloads = tokio::task::JoinSet::new();
    for _ in 0..3 {
        let get = http.get(attachment(1)).bearer_auth(&token);
        downloads.spawn(async move { get.send().await.unwrap().bytes().await.unwrap() });
    }
    while let Some(body) = downloads.join_next().await {
        let body = body.unwrap();
        assert!(body.len() == BODY && body.iter().all(|b| *b == 1), "anexo baixado incompleto: {}", body.len());
    }
    eprintln!("três downloads de 50 MiB juntos: ok em {:?}", start.elapsed());
}
