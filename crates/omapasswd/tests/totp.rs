//! Códigos 2FA pelo daemon: códigos de recuperação marcados como usados,
//! segredo validado antes de salvar, QR lido de uma imagem e o desvio de
//! relógio no status.

mod support;

use omapasswd::client::{Client, ClientError};
use omapasswd::daemon::{server, session::Daemon};
use omapasswd_proto::ipc::{Role, codes};
use serde_json::{Value, json};
use support::PASSWORD;

const URI: &str = "otpauth://totp/Exemplo:ana%40exemplo.com?secret=JBSWY3DPEHPK3PXP&issuer=Exemplo";

fn code(r: Result<Value, ClientError>) -> i64 {
    match r {
        Err(ClientError::Rpc(e)) => e.code,
        other => panic!("esperava erro, veio {other:?}"),
    }
}

async fn account(s: &support::TestServer, dir: &tempfile::TempDir) -> Client {
    let socket = dir.path().join("rt/daemon.sock");
    let listener = server::bind(&socket).unwrap();
    tokio::spawn(server::serve(listener, Daemon::new(dir.path().join("data"))));
    let mut c = Client::connect(&socket, Role::Gui, "teste").await.unwrap();
    let invite = {
        let db = s.pool.get().await.unwrap();
        omapasswd_server::invites::create(&db, 3600, "teste").await.unwrap()
    };
    let req = |fp: Option<&str>| json!({ "server_url": s.url, "invite": invite, "email": "ana@exemplo.com", "password": PASSWORD, "fingerprint": fp });
    let fp = c.call("account.register", req(None)).await.unwrap()["fingerprint"].as_str().unwrap().to_owned();
    c.call("account.register", req(Some(&fp))).await.unwrap();
    c
}

fn login(totp: &str) -> Value {
    json!({
        "title": "Exemplo",
        "data": {
            "type": "login", "username": "ana", "password": "segredo", "urls": [],
            "totp": totp,
            "recovery_codes": [{ "code": "aaaa-1111" }, { "code": "bbbb-2222" }, { "code": "cccc-3333" }],
        },
    })
}

#[tokio::test]
async fn recovery_codes_totp_validation_qr_and_clock() {
    unsafe { std::env::set_var("OMAPASSWD_TEST_KDF_FLOOR", "1") };
    let s = support::start().await;
    let dir = tempfile::tempdir().unwrap();
    let mut c = account(&s, &dir).await;

    c.call("sync", json!(null)).await.unwrap();
    let vaults = c.call("vaults", json!(null)).await.unwrap();
    let personal = vaults[0]["vault_id"].clone();
    // Segredo inválido não é salvo.
    let r = c.call("item.save", json!({ "vault": personal, "item": login("não é base32!") })).await;
    assert_eq!(code(r), codes::INVALID_PARAMS);
    let saved = c.call("item.save", json!({ "vault": personal, "item": login(URI) })).await.unwrap();
    let (vault, id) = (saved["vault_id"].clone(), saved["id"].clone());

    // Sem revelar, os códigos ficam escondidos, mas a contagem continua possível.
    let hidden = c.call("get", json!({ "vault": vault, "item": id })).await.unwrap();
    let codes_hidden = hidden["item"]["data"]["recovery_codes"].as_array().unwrap().clone();
    assert_eq!(codes_hidden.len(), 3);
    assert!(codes_hidden.iter().all(|c| c["code"] == json!("••••••") && c["used"] == json!(false)));

    // Marcar um como usado grava uma revisão e devolve quantos restam.
    let r =
        c.call("recovery_code.mark", json!({ "vault": vault, "item": id, "index": 1, "used": true })).await.unwrap();
    assert_eq!(r["remaining"], json!(2));
    let shown = c.call("get", json!({ "vault": vault, "item": id, "reveal": true })).await.unwrap();
    assert_eq!(shown["item"]["data"]["recovery_codes"][1], json!({ "code": "bbbb-2222", "used": true }));
    let r = c.call("recovery_code.mark", json!({ "vault": vault, "item": id, "index": 9, "used": true })).await;
    assert_eq!(code(r), codes::NOT_FOUND);
    let history = c.call("history", json!({ "vault": vault, "item": id })).await.unwrap();
    assert_eq!(history.as_array().unwrap().len(), 1, "a versão anterior fica no histórico");

    // Colar a URI ou ler o QR de uma imagem mostra emissor e conta.
    let d = c.call("totp.parse", json!({ "text": URI })).await.unwrap();
    assert_eq!((d["issuer"].clone(), d["account"].clone()), (json!("Exemplo"), json!("ana@exemplo.com")));
    assert_eq!(code(c.call("totp.parse", json!({ "text": "otpauth://totp/x?digits=6" })).await), codes::INVALID_PARAMS);
    let fixture = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/totp-qr.png");
    let scanned = c.call("totp.scan", json!({ "source": "file", "path": fixture })).await.unwrap();
    assert!(scanned["text"].as_str().unwrap().starts_with("otpauth://totp/"));
    assert_eq!(scanned["issuer"], json!("Exemplo"));

    // Código atual com o tempo restante.
    let t = c.call("totp", json!({ "vault": vault, "item": id })).await.unwrap();
    assert_eq!(t["code"].as_str().unwrap().len(), 6);
    assert!((1..=30).contains(&t["remaining"].as_u64().unwrap()));

    // Relógio certo: o status não avisa nada.
    c.call("sync", json!(null)).await.unwrap();
    assert_eq!(c.call("status", json!(null)).await.unwrap()["clock_skew"], json!(null));
}
