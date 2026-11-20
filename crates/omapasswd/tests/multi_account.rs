//! Várias contas no mesmo dispositivo, inclusive em servidores diferentes.

mod support;

use omapasswd::client::Client;
use omapasswd::daemon::{server, session::Daemon};
use omapasswd_proto::ipc::Role;
use serde_json::{Value, json};
use support::PASSWORD;

async fn add(c: &mut Client, s: &support::TestServer, email: &str, password: &str, secret_key: &str) {
    let r = c
        .call(
            "account.add",
            json!({ "server_url": s.url, "email": email, "password": password, "secret_key": secret_key, "fingerprint": s.identity.fingerprint() }),
        )
        .await
        .unwrap();
    assert!(r["account_id"].is_string(), "{r}");
}

fn unlocked(list: &Value) -> Vec<String> {
    let mut v: Vec<String> = list
        .as_array()
        .unwrap()
        .iter()
        .filter(|a| a["unlocked"] == json!(true))
        .map(|a| a["email"].as_str().unwrap().to_owned())
        .collect();
    v.sort();
    v
}

#[tokio::test]
async fn two_servers_batch_unlock_and_per_account_lock() {
    let pessoal = support::start().await;
    let testes = support::start().await;
    let a = support::register(&pessoal, "eu@pessoal.com").await;
    let b = support::register(&testes, "eu@testes.com").await;
    // Uma terceira conta, com outra senha.
    let other = {
        let client = testes.pool.get().await.unwrap();
        let invite = omapasswd_server::invites::create(&client, 3600, "t").await.unwrap();
        let id = omapasswd_core::crypto::account::new_id().unwrap();
        let new = omapasswd_core::crypto::account::create_account(
            &id,
            &secrecy::SecretString::from("outra senha"),
            omapasswd_core::crypto::kdf::KdfParams::FLOOR,
        )
        .unwrap();
        let p = new.record.kdf_params;
        let req = omapasswd_proto::api::RegisterRequest {
            invite,
            account_id: id,
            email: "outra@testes.com".into(),
            kdf_salt: new.record.kdf_salt.0.to_vec(),
            kdf_params: omapasswd_proto::api::KdfParamsDto {
                memory_kib: p.memory_kib,
                iterations: p.iterations,
                parallelism: p.parallelism,
            },
            auth_secret: new.auth.expose().to_vec(),
            key_record: serde_json::to_vec(&new.record).unwrap(),
            personal_vault: omapasswd_proto::api::NewVault {
                vault_id: new.personal_vault.vault_id.clone(),
                genesis: serde_json::to_vec(&new.personal_vault.genesis).unwrap(),
                grant: serde_json::to_vec(&new.personal_vault.grant).unwrap(),
            },
            device: omapasswd_proto::api::DeviceInfo { name: "c".into(), kind: "desktop".into() },
        };
        reqwest::Client::new().post(format!("{}/v1/accounts", testes.plain)).json(&req).send().await.unwrap();
        new
    };

    let dir = tempfile::tempdir().unwrap();
    let socket = dir.path().join("rt/daemon.sock");
    tokio::spawn(server::serve(server::bind(&socket).unwrap(), Daemon::new(dir.path().join("data"))));
    let mut c = Client::connect(&socket, Role::Gui, "gui").await.unwrap();
    add(&mut c, &pessoal, "eu@pessoal.com", PASSWORD, &a.secret_key.to_display()).await;
    add(&mut c, &testes, "eu@testes.com", PASSWORD, &b.secret_key.to_display()).await;
    add(&mut c, &testes, "outra@testes.com", "outra senha", &other.secret_key.to_display()).await;

    // Cada conta tem a sua pasta.
    for id in [&a.record.account_id, &b.record.account_id] {
        assert!(dir.path().join("data").join(id).join("device.json").exists());
    }

    c.call("lock", json!(null)).await.unwrap();
    // A senha comum destrava as duas contas em que coincide; a terceira continua travada.
    c.call("unlock", json!({ "password": PASSWORD })).await.unwrap();
    assert_eq!(unlocked(&c.call("accounts", json!(null)).await.unwrap()), ["eu@pessoal.com", "eu@testes.com"]);

    // Travar uma conta só.
    c.call("lock", json!({ "account_id": b.record.account_id })).await.unwrap();
    assert_eq!(unlocked(&c.call("accounts", json!(null)).await.unwrap()), ["eu@pessoal.com"]);
    assert_eq!(c.call("status", json!(null)).await.unwrap()["locked"], json!(false));

    // A outra senha destrava a terceira conta, sem mexer nas demais.
    c.call("unlock", json!({ "password": "outra senha" })).await.unwrap();
    assert_eq!(unlocked(&c.call("accounts", json!(null)).await.unwrap()), ["eu@pessoal.com", "outra@testes.com"]);
}

#[tokio::test]
async fn quick_unlock_needs_system_auth_expires_and_dies_with_the_daemon() {
    let s = support::start().await;
    let a = support::register(&s, "eu@exemplo.com").await;
    let dir = tempfile::tempdir().unwrap();
    let socket = dir.path().join("rt/daemon.sock");
    let mut daemon = Daemon::new(dir.path().join("data"));
    daemon.authorizer = omapasswd::daemon::quick::Authorizer::Fixed(true);
    tokio::spawn(server::serve(server::bind(&socket).unwrap(), daemon.clone()));
    let mut c = Client::connect(&socket, Role::Gui, "gui").await.unwrap();
    add(&mut c, &s, "eu@exemplo.com", PASSWORD, &a.secret_key.to_display()).await;

    // Desligado: não há desbloqueio rápido.
    c.call("lock", json!(null)).await.unwrap();
    assert!(c.call("unlock.quick", json!(null)).await.is_err());
    assert_eq!(c.call("status", json!(null)).await.unwrap()["quick_unlock"], json!(false));

    // Ligado depois de um desbloqueio completo: destrava sem a senha mestra.
    c.call("unlock", json!({ "password": PASSWORD })).await.unwrap();
    c.call("quick.set", json!({ "enabled": true })).await.unwrap();
    c.call("lock", json!(null)).await.unwrap();
    assert_eq!(c.call("status", json!(null)).await.unwrap()["quick_unlock"], json!(true));
    let r = c.call("unlock.quick", json!(null)).await.unwrap();
    assert_eq!(r["unlocked"], json!([a.record.account_id]));

    // Com o polkit negando, não destrava.
    let mut denying = daemon.clone();
    denying.authorizer = omapasswd::daemon::quick::Authorizer::Fixed(false);
    c.call("lock", json!(null)).await.unwrap();
    assert!(denying.call(Role::Gui, "unlock.quick", &json!(null)).await.is_err());

    // Expirado: volta a exigir a senha.
    daemon.session.lock().await.quick_ttl = std::time::Duration::ZERO;
    c.call("unlock", json!({ "password": PASSWORD })).await.unwrap();
    c.call("lock", json!(null)).await.unwrap();
    assert_eq!(c.call("status", json!(null)).await.unwrap()["quick_unlock"], json!(false));
    let err = c.call("unlock.quick", json!(null)).await.unwrap_err();
    assert!(err.to_string().contains("expirou"), "{err}");

    // Um daemon novo (reinício) não tem a chave efêmera.
    let restarted = Daemon::new(dir.path().join("data"));
    assert!(restarted.call(Role::Gui, "unlock.quick", &json!(null)).await.is_err());
    assert_eq!(restarted.call(Role::Gui, "status", &json!(null)).await.unwrap()["quick_unlock"], json!(false));
}
