//! O relé `omapasswd native-host` e o que a extensão pode pedir por ele:
//! mensagens no formato do native messaging, itens limitados ao frame que
//! pede e nada de listar ou exportar o cofre.

mod support;

use omapasswd::client::Client;
use omapasswd::daemon::{server, session::Daemon};
use omapasswd_proto::ipc::{Role, codes};
use serde_json::{Value, json};
use support::PASSWORD;
use support::native::Port;

async fn connected(gui: &mut Client) -> bool {
    gui.call("status", json!(null)).await.unwrap()["extension_connected"].as_bool().unwrap()
}

fn error_code(r: &Value) -> i64 {
    r["error"]["code"].as_i64().unwrap_or_else(|| panic!("esperava erro: {r}"))
}

#[tokio::test]
async fn relay_limits_the_extension_to_the_frame_origin() {
    unsafe { std::env::set_var("OMAPASSWD_TEST_KDF_FLOOR", "1") };
    let s = support::start().await;
    let dir = tempfile::tempdir().unwrap();
    let socket = dir.path().join("rt/daemon.sock");
    let listener = server::bind(&socket).unwrap();
    tokio::spawn(server::serve(listener, Daemon::new(dir.path().join("data"))));
    let mut gui = Client::connect(&socket, Role::Gui, "teste").await.unwrap();
    let invite = {
        let db = s.pool.get().await.unwrap();
        omapasswd_server::invites::create(&db, 3600, "teste").await.unwrap()
    };
    let req = |fp: Option<&str>| json!({ "server_url": s.url, "invite": invite, "email": "ana@exemplo.com", "password": PASSWORD, "fingerprint": fp });
    let fp = gui.call("account.register", req(None)).await.unwrap()["fingerprint"].as_str().unwrap().to_owned();
    gui.call("account.register", req(Some(&fp))).await.unwrap();
    gui.call("sync", json!(null)).await.unwrap();
    let vault = gui.call("vaults", json!(null)).await.unwrap()[0]["vault_id"].clone();
    let login = |title: &str, url: &str, user: &str, pw: &str| {
        json!({ "vault": vault, "item": {
        "title": title,
        "data": { "type": "login", "username": user, "password": pw, "urls": [{ "url": url }],
                  "totp": "JBSWY3DPEHPK3PXP" } } })
    };
    let gh = gui.call("item.save", login("GitHub", "https://github.com", "ana", "senha-velha")).await.unwrap();
    gui.call("item.save", login("Banco", "https://banco.com.br", "ana", "outra")).await.unwrap();
    gui.call(
        "item.save",
        json!({ "vault": vault, "item": { "title": "Visa", "data": { "type": "card", "holder": "ANA",
                "number": "4111 1111 1111 1234", "expiry": "08/2030", "cvv": "123" } } }),
    )
    .await
    .unwrap();

    // Sem a extensão, não conectada; com a porta aberta, conectada mesmo sem
    // nenhum pedido em andamento; fechada a porta, volta a não conectada.
    assert!(!connected(&mut gui).await);
    let idle = Port::open(socket.clone());
    let mut ok = false;
    for _ in 0..50 {
        if connected(&mut gui).await {
            ok = true;
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
    }
    assert!(ok, "a porta aberta deveria contar como extensão conectada");
    drop(idle);
    let mut gone = false;
    for _ in 0..50 {
        if !connected(&mut gui).await {
            gone = true;
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
    }
    assert!(gone, "fechar a porta deveria desconectar");

    let mut port = Port::open(socket.clone());

    // Só os logins do site do frame, sem segredos.
    let r = port.call("suggest", json!({ "url": "https://github.com/login" })).await;
    let items = r["result"].as_array().unwrap();
    assert_eq!(items.len(), 1, "{r}");
    assert_eq!(items[0]["title"], json!("GitHub"));
    assert_eq!(items[0]["username"], json!("ana"));
    assert!(items[0].get("password").is_none());
    let r = port.call("suggest", json!({ "url": "https://github.com.login-seguro.example/login" })).await;
    assert_eq!(r["result"], json!([]));
    // Iframe de outro site: a sugestão traz o domínio do frame.
    let r =
        port.call("suggest", json!({ "url": "https://github.com/embed", "top_url": "https://blog.example/" })).await;
    assert_eq!(r["result"][0]["frame_domain"], json!("github.com"));

    // Preencher confere de novo o site.
    let fill = |url: &str| json!({ "url": url, "vault_id": gh["vault_id"], "item_id": gh["id"] });
    let r = port.call("fill", fill("https://github.com/login")).await;
    assert_eq!(r["result"]["values"]["password"], json!("senha-velha"));
    assert_eq!(error_code(&port.call("fill", fill("https://evil.example/")).await), codes::DENIED);
    // TOTP pelo host exato; cartão em página com HTTPS, com os últimos dígitos na sugestão.
    let mut totp = fill("https://github.com/sessions/two-factor");
    totp["kind"] = json!("totp");
    assert_eq!(port.call("fill", totp).await["result"]["values"]["code"].as_str().unwrap().len(), 6);
    let r = port.call("suggest", json!({ "url": "https://loja.example/checkout", "kind": "card" })).await;
    assert_eq!(r["result"][0]["last4"], json!("1234"));
    assert!(r["result"][0].get("number").is_none());
    // Validade guardada como MM/AAAA: mês e ano separados para a página.
    let card = r["result"][0].clone();
    let filled = port
        .call(
            "fill",
            json!({ "url": "https://loja.example/checkout", "kind": "card",
                               "vault_id": card["vault_id"], "item_id": card["id"] }),
        )
        .await;
    assert_eq!(
        (filled["result"]["values"]["exp_month"].as_str(), filled["result"]["values"]["exp_year"].as_str()),
        (Some("08"), Some("2030")),
        "{filled}"
    );
    let r = port.call("suggest", json!({ "url": "http://loja.example/checkout", "kind": "card" })).await;
    assert_eq!(r["result"], json!([]));

    // Nada de listar, exportar ou apagar.
    for m in ["list", "vaults", "export", "delete", "read", "get", "item.save"] {
        assert_eq!(error_code(&port.call(m, json!({})).await), codes::NOT_ALLOWED, "{m}");
    }

    // Salvar e atualizar.
    let check = |pw: &str| json!({ "url": "https://github.com/login", "username": "ana", "password": pw });
    assert_eq!(port.call("check_login", check("senha-velha")).await["result"]["status"], json!("same"));
    let changed = port.call("check_login", check("senha-nova")).await;
    assert_eq!(changed["result"]["status"], json!("changed"));
    let r = port
        .call(
            "update_login",
            json!({ "url": "https://github.com/settings", "vault_id": changed["result"]["vault_id"],
                    "item_id": changed["result"]["item_id"], "password": "senha-nova" }),
        )
        .await;
    assert!(r.get("error").is_none(), "{r}");
    let history = gui.call("history", json!({ "vault": vault, "item": gh["id"] })).await.unwrap();
    assert_eq!(history[0]["item"]["data"]["password"], json!("senha-velha"), "a anterior fica no histórico");
    let new = json!({ "url": "https://novo.example/cadastro", "username": "ana", "password": "x" });
    assert_eq!(port.call("check_login", new.clone()).await["result"]["status"], json!("new"));
    let targets = port.call("save_targets", json!({})).await;
    assert_eq!(targets["result"].as_array().unwrap().len(), 1);
    let r = port.call("save_login", new).await;
    assert!(r.get("error").is_none(), "{r}");
    let r = port.call("suggest", json!({ "url": "https://www.novo.example/entrar" })).await;
    assert_eq!(r["result"][0]["title"], json!("novo.example"));

    // Travado: a extensão sabe que precisa pedir o desbloqueio.
    gui.call("lock", json!(null)).await.unwrap();
    assert_eq!(error_code(&port.call("suggest", json!({ "url": "https://github.com/" })).await), codes::LOCKED);
    assert_eq!(port.call("status", json!(null)).await["result"]["locked"], json!(true));

    // Sem daemon: erro que o popup explica.
    let mut orphan = Port::open(dir.path().join("nada.sock"));
    let r = orphan.call("status", json!(null)).await;
    assert_eq!(error_code(&r), codes::UNAVAILABLE);
    assert!(r["error"]["message"].as_str().unwrap().contains("não está rodando"));
}

async fn legacy(gui: &mut Client) -> bool {
    gui.call("status", json!(null)).await.unwrap()["legacy_extension"].as_bool().unwrap()
}

#[tokio::test]
async fn legacy_extension_id_is_reported_once_to_the_gui() {
    let dir = tempfile::tempdir().unwrap();
    let socket = dir.path().join("rt/daemon.sock");
    let listener = server::bind(&socket).unwrap();
    tokio::spawn(server::serve(listener, Daemon::new(dir.path().join("data"))));
    let mut gui = Client::connect(&socket, Role::Gui, "teste").await.unwrap();
    let mut events = Client::connect(&socket, Role::Gui, "eventos").await.unwrap();
    assert_eq!(
        omapasswd::native_host::origin_from_args(&["chrome-extension://abc/".into()]).as_deref(),
        Some("chrome-extension://abc/")
    );
    assert_eq!(
        omapasswd::native_host::origin_from_args(&["/usr/lib/mozilla/x.json".into(), "extension@omapasswd.dev".into()])
            .as_deref(),
        Some("extension@omapasswd.dev")
    );

    // A extensão nova (e a do Firefox) não geram aviso.
    for origin in ["chrome-extension://abcdefghijklmnopabcdefghijklmnop/", "extension@omapasswd.dev"] {
        let mut port = Port::open_from(socket.clone(), Some(origin));
        port.call("ping", json!(null)).await;
    }
    assert!(!legacy(&mut gui).await);

    // A antiga, carregada à mão: o status passa a dizer, e a GUI recebe o evento uma vez.
    let mut port = Port::open_from(socket.clone(), Some("chrome-extension://jplaacjndnnlppcdgafkfepeccmhibof/"));
    port.call("ping", json!(null)).await;
    let (method, _) = tokio::time::timeout(std::time::Duration::from_secs(5), events.next_notification())
        .await
        .expect("evento a tempo")
        .unwrap();
    assert_eq!(method, "legacy_extension");
    assert!(legacy(&mut gui).await);
    port.call("ping", json!(null)).await;
    let again = tokio::time::timeout(std::time::Duration::from_millis(300), events.next_notification()).await;
    assert!(again.is_err(), "o aviso sai só uma vez");
}
