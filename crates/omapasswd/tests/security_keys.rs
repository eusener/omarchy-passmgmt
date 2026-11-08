//! Chaves de segurança pelo daemon, contra o servidor de teste, com um
//! autenticador FIDO2 em software no lugar da YubiKey: cadastro (e recusa de
//! chave sem hmac-secret), desbloqueio com PIN, regra dos 14 dias, segundo
//! fator ao registrar outro dispositivo e remoção que vale também nele.

mod support;

use std::sync::Arc;

use omapasswd::client::{Client, ClientError};
use omapasswd::daemon::{server, session::Daemon};
use omapasswd_core::crypto::fido::soft::SoftAuthenticator;
use omapasswd_proto::ipc::{Role, codes};
use serde_json::{Value, json};
use support::PASSWORD;

fn code(r: Result<Value, ClientError>) -> i64 {
    match r {
        Err(ClientError::Rpc(e)) => e.code,
        other => panic!("esperava erro, veio {other:?}"),
    }
}

async fn daemon(dir: &tempfile::TempDir, key: Arc<SoftAuthenticator>) -> Client {
    let socket = dir.path().join("rt/daemon.sock");
    let listener = server::bind(&socket).unwrap();
    tokio::spawn(server::serve(listener, Daemon::new(dir.path().join("data")).with_authenticator(key)));
    Client::connect(&socket, Role::Gui, "teste").await.unwrap()
}

async fn register(s: &support::TestServer, c: &mut Client, email: &str) -> Value {
    let invite = {
        let db = s.pool.get().await.unwrap();
        omapasswd_server::invites::create(&db, 3600, "teste").await.unwrap()
    };
    let req = |fp: Option<&str>| json!({ "server_url": s.url, "invite": invite, "email": email, "password": PASSWORD, "fingerprint": fp });
    let fp = c.call("account.register", req(None)).await.unwrap()["fingerprint"].as_str().unwrap().to_owned();
    c.call("account.register", req(Some(&fp))).await.unwrap()["kit"].clone()
}

/// Muda no `device.json` quando a senha foi usada pela última vez.
fn set_password_used_at(dir: &tempfile::TempDir, at: i64) {
    let data = dir.path().join("data");
    for e in std::fs::read_dir(&data).unwrap().flatten() {
        let path = e.path().join("device.json");
        if let Ok(bytes) = std::fs::read(&path) {
            let mut v: Value = serde_json::from_slice(&bytes).unwrap();
            v["password_used_at"] = json!(at);
            std::fs::write(&path, serde_json::to_vec(&v).unwrap()).unwrap();
        }
    }
}

fn now_ms() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_millis() as i64
}

#[tokio::test]
async fn security_key_unlocks_is_required_for_new_devices_and_removal_propagates() {
    unsafe { std::env::set_var("OMAPASSWD_TEST_KDF_FLOOR", "1") };
    let s = support::start().await;
    let key = Arc::new(SoftAuthenticator::new(Some("1234")));

    // Uma chave antiga, sem hmac-secret, é recusada com o motivo.
    let old_dir = tempfile::tempdir().unwrap();
    let mut old = daemon(&old_dir, Arc::new(SoftAuthenticator::without_hmac_secret(Some("1234")))).await;
    register(&s, &mut old, "outra@exemplo.com").await;
    let r = old.call("security_keys.add", json!({ "name": "Antiga", "pin": "1234" })).await;
    match r {
        Err(ClientError::Rpc(e)) => {
            assert_eq!(e.code, codes::SECURITY_KEY);
            assert!(e.message.contains("hmac-secret"), "{}", e.message);
        }
        other => panic!("{other:?}"),
    }

    // Desktop: cadastra a chave.
    let a_dir = tempfile::tempdir().unwrap();
    let mut a = daemon(&a_dir, key.clone()).await;
    let kit = register(&s, &mut a, "ana@exemplo.com").await;
    a.call("sync", json!(null)).await.unwrap();
    assert_eq!(
        code(a.call("security_keys.add", json!({ "name": "YubiKey", "pin": "9999" })).await),
        codes::SECURITY_KEY
    );
    let added = a.call("security_keys.add", json!({ "name": "YubiKey", "pin": "1234" })).await.unwrap();
    let method_id = added["method_id"].as_str().unwrap().to_owned();
    let list = a.call("security_keys", json!({})).await.unwrap();
    assert_eq!(list["keys"][0]["name"], json!("YubiKey"));
    assert_eq!(list["require_second_factor"], json!(false));

    // Trava e destrava com a chave e o PIN.
    a.call("lock", json!(null)).await.unwrap();
    let st = a.call("status", json!(null)).await.unwrap();
    assert_eq!(st["security_key"]["enrolled"], json!(true));
    assert_eq!(st["security_key"]["password_required"], json!(false));
    assert_eq!(st["security_key"]["connected"], json!(true));
    assert_eq!(code(a.call("unlock.fido2", json!({ "pin": "0000" })).await), codes::SECURITY_KEY);
    a.call("unlock.fido2", json!({ "pin": "1234" })).await.unwrap();
    assert_eq!(a.call("status", json!(null)).await.unwrap()["locked"], json!(false));
    // Destravado pela chave, o sync continua: o token abre com a chave local.
    let synced = a.call("sync", json!(null)).await.unwrap();
    assert!(synced[0].get("error").is_none(), "{synced}");

    // Chave desconectada: erro claro.
    a.call("lock", json!(null)).await.unwrap();
    key.present.store(false, std::sync::atomic::Ordering::SeqCst);
    assert_eq!(a.call("status", json!(null)).await.unwrap()["security_key"]["connected"], json!(false));
    assert_eq!(code(a.call("unlock.fido2", json!({ "pin": "1234" })).await), codes::SECURITY_KEY);
    key.present.store(true, std::sync::atomic::Ordering::SeqCst);

    // 14 dias sem a senha: a chave não basta.
    set_password_used_at(&a_dir, now_ms() - 15 * 24 * 3600 * 1000);
    assert_eq!(a.call("status", json!(null)).await.unwrap()["security_key"]["password_required"], json!(true));
    assert_eq!(code(a.call("unlock.fido2", json!({ "pin": "1234" })).await), codes::PASSWORD_REQUIRED);
    a.call("unlock", json!({ "password": PASSWORD })).await.unwrap();
    a.call("lock", json!(null)).await.unwrap();
    a.call("unlock.fido2", json!({ "pin": "1234" })).await.unwrap();

    // Exige a chave para registrar dispositivos.
    a.call("security_keys.require", json!({ "required": true })).await.unwrap();
    let b_dir = tempfile::tempdir().unwrap();
    let mut b = daemon(&b_dir, key.clone()).await;
    let add = |pin: Option<&str>| {
        let mut p = json!({ "server_url": s.url, "email": "ana@exemplo.com", "password": PASSWORD,
                            "secret_key": kit["secret_key"], "fingerprint": s.identity.fingerprint(),
                            "device_name": "notebook" });
        if let Some(pin) = pin {
            p["security_key_pin"] = json!(pin);
        }
        p
    };
    assert_eq!(code(b.call("account.add", add(None)).await), codes::SECOND_FACTOR);
    assert_eq!(code(b.call("account.add", add(Some("0000"))).await), codes::SECURITY_KEY);
    b.call("account.add", add(Some("1234"))).await.unwrap();
    // O método veio sincronizado: o notebook também destrava com a chave.
    b.call("lock", json!(null)).await.unwrap();
    b.call("unlock.fido2", json!({ "pin": "1234" })).await.unwrap();

    // O desktop remove a chave (com a senha): a chave de conta é trocada.
    assert_eq!(
        code(a.call("security_keys.remove", json!({ "method_id": method_id, "password": "errada" })).await),
        codes::UNLOCK_FAILED
    );
    a.call("security_keys.remove", json!({ "method_id": method_id, "password": PASSWORD })).await.unwrap();
    assert_eq!(a.call("security_keys", json!({})).await.unwrap()["keys"], json!([]));
    // Sem chaves, o segundo fator deixa de ser exigido.
    assert_eq!(a.call("security_keys", json!({})).await.unwrap()["require_second_factor"], json!(false));
    a.call("lock", json!(null)).await.unwrap();
    assert_eq!(code(a.call("unlock.fido2", json!({ "pin": "1234" })).await), codes::NOT_FOUND);
    a.call("unlock", json!({ "password": PASSWORD })).await.unwrap();
    let synced = a.call("sync", json!(null)).await.unwrap();
    assert!(synced[0].get("error").is_none(), "{synced}");

    // O notebook recebe o registro novo no sync: a chave removida não abre mais.
    let synced = b.call("sync", json!(null)).await.unwrap();
    assert!(synced[0].get("error").is_none(), "{synced}");
    b.call("lock", json!(null)).await.unwrap();
    assert_eq!(b.call("status", json!(null)).await.unwrap()["security_key"]["enrolled"], json!(false));
    assert_eq!(code(b.call("unlock.fido2", json!({ "pin": "1234" })).await), codes::NOT_FOUND);
    b.call("unlock", json!({ "password": PASSWORD })).await.unwrap();
    let synced = b.call("sync", json!(null)).await.unwrap();
    assert!(synced[0].get("error").is_none(), "{synced}");
}
