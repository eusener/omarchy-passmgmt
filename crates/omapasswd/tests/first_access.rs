//! Primeiro acesso, desbloqueio offline e atraso depois de erros, pelo daemon.

mod support;

use std::os::unix::fs::PermissionsExt;

use omapasswd::client::{Client, ClientError};
use omapasswd::daemon::{server, session::Daemon};
use omapasswd_proto::ipc::{Role, codes};
use serde_json::{Value, json};
use support::{PASSWORD, register};

async fn daemon(dir: &tempfile::TempDir) -> Client {
    let socket = dir.path().join("rt/daemon.sock");
    let listener = server::bind(&socket).unwrap();
    tokio::spawn(server::serve(listener, Daemon::new(dir.path().join("data"))));
    Client::connect(&socket, Role::Gui, "teste").await.unwrap()
}

fn rpc_code(r: Result<Value, ClientError>) -> (i64, String) {
    match r {
        Err(ClientError::Rpc(e)) => (e.code, e.message),
        other => panic!("esperava erro, veio {other:?}"),
    }
}

#[tokio::test]
async fn first_access_pins_the_server_and_then_unlocks_offline() {
    let s = support::start().await;
    let new = register(&s, "eu@exemplo.com").await;
    let dir = tempfile::tempdir().unwrap();
    let mut c = daemon(&dir).await;
    let secret_key = new.secret_key.to_display().to_string();
    let add = |fingerprint: Option<String>| {
        json!({
            "server_url": s.url, "email": "eu@exemplo.com", "password": PASSWORD,
            "secret_key": secret_key, "fingerprint": fingerprint, "device_name": "teste",
        })
    };

    // Primeira chamada: só pede a confirmação da impressão digital.
    let r = c.call("account.add", add(None)).await.unwrap();
    assert_eq!(r["needs_confirmation"], json!(true));
    let fingerprint = r["fingerprint"].as_str().unwrap().to_owned();
    assert_eq!(fingerprint, s.identity.fingerprint());
    // Impressão digital diferente da do servidor: recusado.
    assert!(c.call("account.add", add(Some("SHA256:0000".into()))).await.is_err());
    // Confirmada: entra, fixa a chave do servidor e grava o device.json privado.
    let r = c.call("account.add", add(Some(fingerprint))).await.unwrap();
    assert_eq!(r["account_id"], json!(new.record.account_id));
    let device = dir.path().join("data").join(&new.record.account_id).join("device.json");
    assert_eq!(std::fs::metadata(&device).unwrap().permissions().mode() & 0o777, 0o600);
    assert!(dir.path().join("data/CACHEDIR.TAG").exists());
    let text = std::fs::read_to_string(&device).unwrap();
    assert!(!text.contains(PASSWORD));
    assert_eq!(c.call("status", json!(null)).await.unwrap()["locked"], json!(false));

    // Trava e destrava sem rede: só a senha, a Secret Key fica no dispositivo.
    c.call("lock", json!(null)).await.unwrap();
    assert_eq!(c.call("status", json!(null)).await.unwrap()["locked"], json!(true));
    drop(s);
    let r = c.call("unlock", json!({ "password": PASSWORD })).await.unwrap();
    assert_eq!(r["unlocked"], json!([new.record.account_id]));
}

#[tokio::test]
async fn wrong_password_and_wrong_secret_key_fail_the_same_way() {
    let s = support::start().await;
    let new = register(&s, "eu@exemplo.com").await;
    let dir = tempfile::tempdir().unwrap();
    let mut c = daemon(&dir).await;
    let fingerprint = s.identity.fingerprint();
    let other_sk = omapasswd_core::crypto::kdf::SecretKey::generate().unwrap().to_display().to_string();
    let base = |password: &str, secret_key: &str| {
        json!({
            "server_url": s.url, "email": "eu@exemplo.com", "password": password,
            "secret_key": secret_key, "fingerprint": fingerprint,
        })
    };
    let (code_pw, msg_pw) = rpc_code(c.call("account.add", base("errada", &new.secret_key.to_display())).await);
    let (code_sk, msg_sk) = rpc_code(c.call("account.add", base(PASSWORD, &other_sk)).await);
    let (code_mail, msg_mail) = rpc_code(
        c.call(
            "account.add",
            json!({ "server_url": s.url, "email": "ninguem@exemplo.com", "password": PASSWORD, "secret_key": other_sk, "fingerprint": fingerprint }),
        )
        .await,
    );
    assert_eq!((code_pw, &msg_pw), (codes::UNLOCK_FAILED, &msg_sk));
    assert_eq!(code_sk, codes::UNLOCK_FAILED);
    assert_eq!((code_mail, &msg_mail), (codes::UNLOCK_FAILED, &msg_pw));
}

#[tokio::test]
async fn repeated_wrong_passwords_get_a_growing_delay() {
    let s = support::start().await;
    let new = register(&s, "eu@exemplo.com").await;
    let dir = tempfile::tempdir().unwrap();
    let mut c = daemon(&dir).await;
    let fingerprint = s.identity.fingerprint();
    c.call(
        "account.add",
        json!({ "server_url": s.url, "email": "eu@exemplo.com", "password": PASSWORD, "secret_key": new.secret_key.to_display().to_string(), "fingerprint": fingerprint }),
    )
    .await
    .unwrap();
    c.call("lock", json!(null)).await.unwrap();
    for _ in 0..3 {
        let (code, _) = rpc_code(c.call("unlock", json!({ "password": "errada" })).await);
        assert_eq!(code, codes::UNLOCK_FAILED);
    }
    // Agora, nem a senha certa entra antes do atraso.
    let (_, msg) = rpc_code(c.call("unlock", json!({ "password": PASSWORD })).await);
    assert!(msg.contains("aguarde"), "{msg}");
    tokio::time::sleep(std::time::Duration::from_millis(1100)).await;
    assert!(c.call("unlock", json!({ "password": PASSWORD })).await.is_ok());
}
