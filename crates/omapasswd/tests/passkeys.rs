//! Passkeys pela porta da extensão, contra o servidor de teste: criar,
//! listar e assinar; o RP ID conferido; a verificação do usuário expirando e
//! voltando pela reverificação; e a passkey usada em outro dispositivo depois
//! do sync.

mod support;

use omapasswd::client::Client;
use omapasswd::daemon::{quick::Authorizer, server, session::Daemon};
use omapasswd_proto::b64;
use omapasswd_proto::ipc::{Role, codes};
use p256::ecdsa::signature::Verifier;
use p256::pkcs8::DecodePublicKey;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use support::PASSWORD;
use support::native::Port;

fn error_code(r: &Value) -> i64 {
    r["error"]["code"].as_i64().unwrap_or_else(|| panic!("esperava erro: {r}"))
}

async fn daemon(dir: &tempfile::TempDir) -> (std::path::PathBuf, Client) {
    let socket = dir.path().join("rt/daemon.sock");
    let listener = server::bind(&socket).unwrap();
    let mut d = Daemon::new(dir.path().join("data"));
    d.authorizer = Authorizer::Fixed(true);
    tokio::spawn(server::serve(listener, d));
    let c = Client::connect(&socket, Role::Gui, "teste").await.unwrap();
    (socket, c)
}

fn cdh(text: &str) -> String {
    b64::encode(&Sha256::digest(text.as_bytes()))
}

#[tokio::test]
async fn passkeys_are_created_used_reverified_and_synced() {
    unsafe {
        std::env::set_var("OMAPASSWD_TEST_KDF_FLOOR", "1");
        std::env::set_var("OMAPASSWD_TEST_UV_WINDOW_MS", "2000");
    }
    let s = support::start().await;
    let a_dir = tempfile::tempdir().unwrap();
    let (socket, mut gui) = daemon(&a_dir).await;
    let invite = {
        let db = s.pool.get().await.unwrap();
        omapasswd_server::invites::create(&db, 3600, "teste").await.unwrap()
    };
    let req = |fp: Option<&str>| json!({ "server_url": s.url, "invite": invite, "email": "ana@exemplo.com", "password": PASSWORD, "fingerprint": fp });
    let fp = gui.call("account.register", req(None)).await.unwrap()["fingerprint"].as_str().unwrap().to_owned();
    let kit = gui.call("account.register", req(Some(&fp))).await.unwrap()["kit"].clone();
    gui.call("sync", json!(null)).await.unwrap();
    let mut port = Port::open(socket.clone());

    let create = |url: &str, rp: &str, uv: bool| {
        json!({
        "url": url, "rp_id": rp, "algorithms": [-7, -8], "client_data_hash": cdh("cadastro"), "uv_required": uv,
        "user": { "id": b64::encode(b"usuario-1"), "name": "ana", "display_name": "Ana" } })
    };
    // RP ID de outro domínio ou sufixo público: recusado.
    assert_eq!(
        error_code(&port.call("passkey.create", create("https://evil.example/", "exemplo.com", false)).await),
        codes::DENIED
    );
    assert_eq!(
        error_code(&port.call("passkey.create", create("https://app.exemplo.com.br/", "com.br", false)).await),
        codes::DENIED
    );
    // Logo depois do desbloqueio, a verificação do usuário vale.
    let r = port.call("passkey.create", create("https://app.exemplo.com/registro", "exemplo.com", true)).await;
    let reg = r["result"].clone();
    assert_eq!(reg["user_verified"], json!(true), "{r}");
    assert_eq!(reg["algorithm"], json!(-7));
    // A mesma conta de novo (excludeCredentials): recusado.
    let mut again = create("https://exemplo.com/", "exemplo.com", false);
    again["exclude"] = json!([reg["credential_id"]]);
    assert_eq!(error_code(&port.call("passkey.create", again).await), codes::PASSKEY_EXISTS);

    // Listar e assinar.
    let list = port.call("passkey.list", json!({ "url": "https://exemplo.com/login", "rp_id": "exemplo.com" })).await;
    let pk = list["result"][0].clone();
    assert_eq!(pk["user_name"], json!("ana"));
    assert!(pk.get("private_key").is_none());
    let none = port.call("passkey.list", json!({ "url": "https://outro.example/", "rp_id": "outro.example" })).await;
    assert_eq!(none["result"], json!([]));

    // O popup da extensão também mostra a passkey do site (sem chave privada),
    // mas `fill` não entrega nada dela.
    let sg = port.call("suggest", json!({ "url": "https://app.exemplo.com/login", "kind": "passkey" })).await;
    assert_eq!(sg["result"][0]["passkey"], json!(true), "{sg}");
    assert_eq!(sg["result"][0]["username"], json!("ana"));
    assert!(sg["result"][0].get("private_key").is_none());
    let sg = port.call("suggest", json!({ "url": "https://outro.example/", "kind": "passkey" })).await;
    assert_eq!(sg["result"], json!([]));
    let f = port
        .call(
            "fill",
            json!({ "url": "https://exemplo.com/", "kind": "passkey",
                                      "vault_id": pk["vault_id"], "item_id": pk["id"] }),
        )
        .await;
    assert!(f.get("error").is_some(), "{f}");
    let get = |uv: bool| {
        json!({ "url": "https://exemplo.com/login", "rp_id": "exemplo.com", "vault_id": pk["vault_id"],
                                "item_id": pk["id"], "client_data_hash": cdh("login"), "uv_required": uv })
    };
    let a = port.call("passkey.get", get(true)).await["result"].clone();
    assert_eq!(a["user_handle"], json!(b64::encode(b"usuario-1")));
    // A assinatura confere com a chave pública entregue no cadastro.
    let key =
        p256::ecdsa::VerifyingKey::from_public_key_der(&b64::decode(reg["public_key"].as_str().unwrap()).unwrap())
            .unwrap();
    let mut msg = b64::decode(a["auth_data"].as_str().unwrap()).unwrap();
    msg.extend_from_slice(&Sha256::digest(b"login"));
    let sig = p256::ecdsa::Signature::from_der(&b64::decode(a["signature"].as_str().unwrap()).unwrap()).unwrap();
    key.verify(&msg, &sig).unwrap();

    // Passada a janela, o site que exige UV recebe UV_REQUIRED; quem não exige assina sem UV.
    tokio::time::sleep(std::time::Duration::from_millis(2100)).await;
    assert_eq!(error_code(&port.call("passkey.get", get(true)).await), codes::UV_REQUIRED);
    assert_eq!(port.call("passkey.get", get(false)).await["result"]["user_verified"], json!(false));
    let r = port.call("reverify", json!(null)).await;
    assert_eq!(r["result"]["verified"], json!(true), "{r}");
    assert_eq!(port.call("passkey.get", get(true)).await["result"]["user_verified"], json!(true));

    // Outro dispositivo da conta usa a passkey depois do sync.
    gui.call("sync", json!(null)).await.unwrap();
    let b_dir = tempfile::tempdir().unwrap();
    let (b_socket, mut b) = daemon(&b_dir).await;
    b.call(
        "account.add",
        json!({ "server_url": s.url, "email": "ana@exemplo.com", "password": PASSWORD, "secret_key": kit["secret_key"],
                "fingerprint": s.identity.fingerprint(), "device_name": "notebook" }),
    )
    .await
    .unwrap();
    b.call("sync", json!(null)).await.unwrap();
    let mut b_port = Port::open(b_socket);
    let list = b_port.call("passkey.list", json!({ "url": "https://exemplo.com/", "rp_id": "exemplo.com" })).await;
    assert_eq!(list["result"].as_array().unwrap().len(), 1, "{list}");
    let r = b_port.call("passkey.get", get(false)).await;
    assert!(r.get("error").is_none(), "{r}");
}
