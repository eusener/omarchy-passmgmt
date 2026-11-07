//! Cadastro com convite, Emergency Kit, inclusão por QR, dispositivos e
//! configurações, pelo daemon e contra o servidor de teste.

mod support;

use omapasswd::client::{Client, ClientError};
use omapasswd::daemon::{server, session::Daemon};
use omapasswd_proto::ipc::{Role, codes};
use serde_json::{Value, json};
use support::PASSWORD;

async fn daemon(dir: &tempfile::TempDir) -> Client {
    let socket = dir.path().join("rt/daemon.sock");
    let listener = server::bind(&socket).unwrap();
    tokio::spawn(server::serve(listener, Daemon::new(dir.path().join("data"))));
    Client::connect(&socket, Role::Gui, "teste").await.unwrap()
}

fn code(r: Result<Value, ClientError>) -> i64 {
    match r {
        Err(ClientError::Rpc(e)) => e.code,
        other => panic!("esperava erro, veio {other:?}"),
    }
}

async fn invite(s: &support::TestServer) -> String {
    let client = s.pool.get().await.unwrap();
    omapasswd_server::invites::create(&client, 3600, "teste").await.unwrap()
}

/// Cadastra pelo daemon, confirmando a impressão digital, e devolve o Kit.
async fn register(c: &mut Client, s: &support::TestServer, email: &str, invite: &str) -> Value {
    let req = |fp: Option<&str>| {
        json!({ "server_url": s.url, "invite": invite, "email": email, "password": PASSWORD,
                "fingerprint": fp, "device_name": "desktop" })
    };
    let r = c.call("account.register", req(None)).await.unwrap();
    assert_eq!(r["needs_confirmation"], json!(true));
    let fp = r["fingerprint"].as_str().unwrap().to_owned();
    c.call("account.register", req(Some(&fp))).await.unwrap()
}

#[tokio::test]
async fn register_with_invite_shows_the_kit_and_rejects_reused_invites() {
    unsafe { std::env::set_var("OMAPASSWD_TEST_KDF_FLOOR", "1") };
    let s = support::start().await;
    let dir = tempfile::tempdir().unwrap();
    let mut c = daemon(&dir).await;
    let code_ = invite(&s).await;

    let r = register(&mut c, &s, "Eu@Exemplo.com", &code_).await;
    let kit = &r["kit"];
    assert_eq!(kit["email"], json!("eu@exemplo.com"));
    assert_eq!(kit["server_url"], json!(s.url));
    assert!(kit["secret_key"].as_str().unwrap().starts_with("OP1-"));
    assert_eq!(kit["server_fingerprint"], json!(s.identity.fingerprint()));
    assert_eq!(c.call("status", json!(null)).await.unwrap()["locked"], json!(false));

    // Reexibir o Kit pede a senha mestra de novo, mesmo destravado.
    assert_eq!(code(c.call("account.kit", json!({ "password": "errada" })).await), codes::UNLOCK_FAILED);
    let again = c.call("account.kit", json!({ "password": PASSWORD })).await.unwrap();
    assert_eq!(&again, kit);

    // O convite foi consumido: um segundo cadastro com ele é recusado.
    let dir2 = tempfile::tempdir().unwrap();
    let mut c2 = daemon(&dir2).await;
    let fp = s.identity.fingerprint();
    let r = c2
        .call(
            "account.register",
            json!({ "server_url": s.url, "invite": code_, "email": "outra@exemplo.com",
                    "password": PASSWORD, "fingerprint": fp }),
        )
        .await;
    assert_eq!(code(r), codes::DENIED);
}

#[tokio::test]
async fn qr_pairing_needs_only_the_password_and_devices_can_be_revoked() {
    unsafe { std::env::set_var("OMAPASSWD_TEST_KDF_FLOOR", "1") };
    let s = support::start().await;
    let home_dir = tempfile::tempdir().unwrap();
    let mut home = daemon(&home_dir).await;
    let code_ = invite(&s).await;
    let kit = register(&mut home, &s, "eu@exemplo.com", &code_).await["kit"].clone();

    // O desktop mostra o QR; o notebook o lê e recebe e-mail e servidor.
    let started = home.call("pair.start", json!({})).await.unwrap();
    let qr = started["qr"].as_str().unwrap().to_owned();
    assert!(qr.starts_with("omapasswd-pair:1:"));
    let laptop_dir = tempfile::tempdir().unwrap();
    let mut laptop = daemon(&laptop_dir).await;
    let joined = laptop.call("pair.join", json!({ "qr": qr })).await.unwrap();
    assert_eq!(joined["email"], json!("eu@exemplo.com"));
    // O mesmo QR não serve duas vezes.
    let mut third = daemon(&tempfile::tempdir().unwrap()).await;
    assert_eq!(code(third.call("pair.join", json!({ "qr": qr })).await), codes::NOT_FOUND);

    // Só a senha mestra: a impressão digital vem do desktop, não é perguntada.
    let r = laptop
        .call("account.add", json!({ "pairing": joined["pairing"], "password": PASSWORD, "device_name": "notebook" }))
        .await
        .unwrap();
    assert_eq!(r["account_id"], kit["account_id"]);
    let laptop_kit = laptop.call("account.kit", json!({ "password": PASSWORD })).await.unwrap();
    assert_eq!(laptop_kit["secret_key"], kit["secret_key"]);

    // O desktop vê os dois dispositivos e revoga o notebook como roubado.
    let list = home.call("devices", json!({})).await.unwrap();
    let list = list.as_array().unwrap();
    assert_eq!(list.len(), 2);
    let notebook = list.iter().find(|d| d["name"] == json!("notebook")).unwrap();
    let current = list.iter().find(|d| d["current"] == json!(true)).unwrap();
    assert_eq!(
        code(home.call("device.revoke", json!({ "device_id": current["device_id"] })).await),
        codes::INVALID_PARAMS,
        "o dispositivo atual não se revoga"
    );
    let r = home
        .call("device.revoke", json!({ "device_id": notebook["device_id"], "lost_or_stolen": true }))
        .await
        .unwrap();
    assert_eq!(r["offer_compromised_flow"], json!(true));
    assert_eq!(home.call("devices", json!({})).await.unwrap().as_array().unwrap().len(), 1);
    // O notebook revogado não sincroniza mais.
    let synced = laptop.call("sync", json!(null)).await.unwrap();
    assert!(synced[0].get("error").is_some(), "{synced}");
}

#[tokio::test]
async fn settings_persist_and_reject_unsafe_values() {
    let dir = tempfile::tempdir().unwrap();
    let mut c = daemon(&dir).await;
    let mut s = c.call("settings", json!(null)).await.unwrap();
    assert_eq!(s["auto_lock_minutes"], json!(10));
    s["auto_lock_minutes"] = json!(3);
    s["breach_check"] = json!(false);
    c.call("settings.set", s.clone()).await.unwrap();
    assert_eq!(code(c.call("settings.set", json!({ "auto_lock_minutes": 0 })).await), codes::INVALID_PARAMS);
    // Um daemon novo na mesma pasta lê o que foi gravado.
    drop(c);
    let saved: Value = serde_json::from_slice(&std::fs::read(dir.path().join("data/settings.json")).unwrap()).unwrap();
    assert_eq!(saved, s);
}
