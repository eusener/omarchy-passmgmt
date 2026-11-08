//! Fluxo de conta comprometida pelo daemon, contra o servidor de teste: um
//! notebook roubado é revogado, a conta troca tudo, o Kit antigo para de
//! funcionar, o novo funciona, e o cofre compartilhado segue com a Bia.

mod support;

use omapasswd::client::{Client, ClientError};
use omapasswd::daemon::{server, session::Daemon};
use omapasswd_proto::ipc::{Role, codes};
use serde_json::{Value, json};
use support::PASSWORD;

const NEW_PASSWORD: &str = "uma senha mestra nova e longa";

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

async fn account(s: &support::TestServer, email: &str) -> (tempfile::TempDir, Client, Value) {
    let dir = tempfile::tempdir().unwrap();
    let mut c = daemon(&dir).await;
    let invite = {
        let db = s.pool.get().await.unwrap();
        omapasswd_server::invites::create(&db, 3600, "teste").await.unwrap()
    };
    let req = |fp: Option<&str>| {
        json!({ "server_url": s.url, "invite": invite, "email": email, "password": PASSWORD, "fingerprint": fp,
                "device_name": "desktop" })
    };
    let fp = c.call("account.register", req(None)).await.unwrap()["fingerprint"].as_str().unwrap().to_owned();
    let kit = c.call("account.register", req(Some(&fp))).await.unwrap()["kit"].clone();
    (dir, c, kit)
}

async fn sign_in(s: &support::TestServer, email: &str, password: &str, secret_key: &str) -> Result<Value, ClientError> {
    let dir = tempfile::tempdir().unwrap();
    let mut c = daemon(&dir).await;
    let fp = s.identity.fingerprint();
    let r = c
        .call(
            "account.add",
            json!({ "server_url": s.url, "email": email, "password": password, "secret_key": secret_key,
                    "fingerprint": fp, "device_name": "outro" }),
        )
        .await;
    std::mem::forget(dir);
    r.map(|_| json!(null))
}

fn vault_named<'a>(vaults: &'a Value, name: &str) -> Option<&'a Value> {
    vaults.as_array().unwrap().iter().find(|v| v["name"] == json!(name))
}

#[tokio::test]
async fn stolen_laptop_leads_to_new_keys_and_a_new_kit() {
    unsafe { std::env::set_var("OMAPASSWD_TEST_KDF_FLOOR", "1") };
    let s = support::start().await;
    let (_a, mut ana, old_kit) = account(&s, "ana@exemplo.com").await;
    let (_b, mut bia, _) = account(&s, "bia@exemplo.com").await;

    // Um cofre compartilhado com a Bia, com um item.
    let familia = ana.call("vault.create", json!({ "name": "Família" })).await.unwrap()["vault_id"].clone();
    ana.call(
        "create",
        json!({ "vault": familia, "title": "Streaming", "username": "familia", "generate_password": true }),
    )
    .await
    .unwrap();
    ana.call("sync", json!(null)).await.unwrap();
    let fp =
        ana.call("vault.share", json!({ "vault": familia, "email": "bia@exemplo.com" })).await.unwrap()["fingerprint"]
            .clone();
    ana.call(
        "vault.share",
        json!({ "vault": familia, "email": "bia@exemplo.com", "permission": "write", "fingerprint": fp }),
    )
    .await
    .unwrap();
    bia.call("sync", json!(null)).await.unwrap();
    let pending = bia.call("shares.pending", json!(null)).await.unwrap();
    bia.call("shares.accept", json!({ "vault_id": familia, "fingerprint": pending[0]["fingerprint"] })).await.unwrap();

    // O notebook da Ana entra pelo QR e depois é roubado.
    let qr = ana.call("pair.start", json!({})).await.unwrap()["qr"].as_str().unwrap().to_owned();
    let laptop_dir = tempfile::tempdir().unwrap();
    let mut laptop = daemon(&laptop_dir).await;
    let joined = laptop.call("pair.join", json!({ "qr": qr })).await.unwrap();
    laptop
        .call("account.add", json!({ "pairing": joined["pairing"], "password": PASSWORD, "device_name": "notebook" }))
        .await
        .unwrap();
    let devices = ana.call("devices", json!({})).await.unwrap();
    let notebook = devices.as_array().unwrap().iter().find(|d| d["name"] == json!("notebook")).unwrap().clone();
    let r =
        ana.call("device.revoke", json!({ "device_id": notebook["device_id"], "lost_or_stolen": true })).await.unwrap();
    assert_eq!(r["offer_compromised_flow"], json!(true));

    // O fluxo pede a senha atual e uma nova diferente.
    let wrong = ana.call("account.compromised", json!({ "password": "errada", "new_password": NEW_PASSWORD })).await;
    assert_eq!(code(wrong), codes::UNLOCK_FAILED);
    let same = ana.call("account.compromised", json!({ "password": PASSWORD, "new_password": PASSWORD })).await;
    assert_eq!(code(same), codes::INVALID_PARAMS);
    let r =
        ana.call("account.compromised", json!({ "password": PASSWORD, "new_password": NEW_PASSWORD })).await.unwrap();
    let kit = &r["kit"];
    assert_eq!(kit["compromised"], json!(true));
    assert_ne!(kit["secret_key"], old_kit["secret_key"]);
    assert_eq!(r["waiting_for_manager"], json!([]));
    assert_eq!(r["failed"], json!([]));

    // O Kit antigo não entra mais; o novo entra e vê o cofre compartilhado.
    let old = sign_in(&s, "ana@exemplo.com", PASSWORD, old_kit["secret_key"].as_str().unwrap()).await;
    assert_eq!(code(old), codes::UNLOCK_FAILED);
    let old_sk_new_pw = sign_in(&s, "ana@exemplo.com", NEW_PASSWORD, old_kit["secret_key"].as_str().unwrap()).await;
    assert_eq!(code(old_sk_new_pw), codes::UNLOCK_FAILED);
    sign_in(&s, "ana@exemplo.com", NEW_PASSWORD, kit["secret_key"].as_str().unwrap()).await.unwrap();

    // Este desktop continua funcionando: trava e destrava com a senha nova.
    ana.call("lock", json!(null)).await.unwrap();
    assert_eq!(code(ana.call("unlock", json!({ "password": PASSWORD })).await), codes::UNLOCK_FAILED);
    ana.call("unlock", json!({ "password": NEW_PASSWORD })).await.unwrap();
    ana.call("create", json!({ "vault": familia, "title": "Banco", "username": "ana", "generate_password": true }))
        .await
        .unwrap();
    let synced = ana.call("sync", json!(null)).await.unwrap();
    assert!(synced[0].get("error").is_none(), "{synced}");

    // A Bia continua no cofre, já na época nova, e recebe o item novo.
    let synced = bia.call("sync", json!(null)).await.unwrap();
    assert!(synced[0].get("error").is_none(), "{synced}");
    let list = bia.call("list", json!({ "vault": familia })).await.unwrap();
    let titles: Vec<_> = list.as_array().unwrap().iter().map(|i| i["title"].clone()).collect();
    assert!(titles.contains(&json!("Banco")), "{titles:?}");
    assert!(vault_named(&bia.call("vaults", json!(null)).await.unwrap(), "Família").is_some());

    // A Bia compartilha um cofre dela com a Ana: a chave nova chega pela
    // declaração assinada pela antiga, sem alerta.
    let casa = bia.call("vault.create", json!({ "name": "Casa" })).await.unwrap()["vault_id"].clone();
    let r = bia.call("vault.share", json!({ "vault": casa, "email": "ana@exemplo.com" })).await.unwrap();
    assert_eq!(r["shared"], json!(true), "{r}");

    // O notebook roubado não sincroniza mais.
    let synced = laptop.call("sync", json!(null)).await.unwrap();
    assert!(synced[0].get("error").is_some(), "{synced}");
}
