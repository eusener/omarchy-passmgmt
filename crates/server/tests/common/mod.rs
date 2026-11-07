//! Infraestrutura dos testes de integração: cada teste ganha um banco novo no
//! PostgreSQL de teste (`TEST_DATABASE_URL`, padrão o contêiner
//! `omapasswd-test-pg` na porta 55432) e um servidor numa porta livre.

#![allow(dead_code)]

use deadpool_postgres::Pool;
use omapasswd_server::{AppState, db, router};

pub const DEFAULT_URL: &str = "postgres://omapasswd:omapasswd@127.0.0.1:55432/omapasswd";

pub struct TestServer {
    pub base: String,
    pub pool: Pool,
    pub db_name: String,
}

fn admin_url() -> String {
    std::env::var("TEST_DATABASE_URL").unwrap_or_else(|_| DEFAULT_URL.to_owned())
}

/// Cria um banco vazio e devolve a URL dele.
pub async fn fresh_database() -> (String, String) {
    let url = admin_url();
    let (client, conn) = tokio_postgres::connect(&url, tokio_postgres::NoTls)
        .await
        .expect(
            "PostgreSQL de teste indisponível: suba o contêiner omapasswd-test-pg (veja README)",
        );
    tokio::spawn(conn);
    let name = format!("t_{}", omapasswd_core::crypto::account::new_id().unwrap());
    client
        .batch_execute(&format!("CREATE DATABASE {name}"))
        .await
        .unwrap();
    let base = url.rsplit_once('/').unwrap().0;
    (format!("{base}/{name}"), name)
}

pub async fn start() -> TestServer {
    start_with(|s| s).await
}

pub async fn start_with(configure: impl FnOnce(AppState) -> AppState) -> TestServer {
    let (url, db_name) = fresh_database().await;
    let pool = db::pool(&url, 8).unwrap();
    db::migrate(&pool).await.unwrap();
    let state = configure(AppState::new(pool.clone()));
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move {
        axum::serve(
            listener,
            router(state).into_make_service_with_connect_info::<std::net::SocketAddr>(),
        )
        .await
        .unwrap();
    });
    TestServer {
        base: format!("http://{addr}"),
        pool,
        db_name,
    }
}

use omapasswd_core::crypto::account::{NewAccount, create_account};
use omapasswd_core::crypto::kdf::KdfParams;
use omapasswd_proto::api::{DeviceInfo, KdfParamsDto, NewVault, RegisterRequest, SessionResponse};

pub const PASSWORD: &str = "senha mestra de teste";

/// Gera um convite direto no banco.
pub async fn invite(s: &TestServer, ttl_secs: u64) -> String {
    let client = s.pool.get().await.unwrap();
    omapasswd_server::invites::create(&client, ttl_secs, "teste")
        .await
        .unwrap()
}

/// Monta o pedido de cadastro como o cliente real: chaves geradas no núcleo.
pub fn register_request(invite: &str, email: &str) -> (RegisterRequest, NewAccount) {
    let account_id = omapasswd_core::crypto::account::new_id().unwrap();
    let new = create_account(
        &account_id,
        &secrecy::SecretString::from(PASSWORD),
        KdfParams::FLOOR,
    )
    .unwrap();
    let p = new.record.kdf_params;
    let req = RegisterRequest {
        invite: invite.to_owned(),
        account_id,
        email: email.to_owned(),
        kdf_salt: new.record.kdf_salt.0.to_vec(),
        kdf_params: KdfParamsDto {
            memory_kib: p.memory_kib,
            iterations: p.iterations,
            parallelism: p.parallelism,
        },
        auth_secret: new.auth.expose().to_vec(),
        key_record: serde_json::to_vec(&new.record).unwrap(),
        personal_vault: NewVault {
            vault_id: new.personal_vault.vault_id.clone(),
            genesis: serde_json::to_vec(&new.personal_vault.genesis).unwrap(),
            grant: serde_json::to_vec(&new.personal_vault.grant).unwrap(),
        },
        device: DeviceInfo {
            name: "desktop de teste".into(),
            kind: "desktop".into(),
        },
    };
    (req, new)
}

/// Cadastra uma conta nova com um convite novo.
pub async fn register(s: &TestServer, email: &str) -> (SessionResponse, NewAccount) {
    let code = invite(s, 3600).await;
    let (req, new) = register_request(&code, email);
    let r = reqwest::Client::new()
        .post(format!("{}/v1/accounts", s.base))
        .json(&req)
        .send()
        .await
        .unwrap();
    assert_eq!(r.status(), 200, "{}", r.text().await.unwrap());
    (r.json().await.unwrap(), new)
}

pub fn client() -> reqwest::Client {
    reqwest::Client::new()
}
