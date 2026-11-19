//! Watchtower e checagem de senhas vazadas pelo daemon, contra um servidor
//! falso da API de faixas: só o prefixo de 5 caracteres sai da máquina, nada
//! sai com a checagem desligada, o cache evita consultas repetidas, e o
//! relatório traz vazadas, reutilizadas, fracas e logins sem 2FA.

mod support;

use std::sync::{Arc, Mutex};

use axum::Router;
use axum::extract::{Path, State};
use axum::http::{HeaderMap, Uri};
use axum::routing::get;
use omapasswd::client::{Client, ClientError};
use omapasswd::daemon::{accounts, server, session::Daemon, watchtower};
use omapasswd_core::breach::{CACHE_TTL_MS, hash_parts};
use omapasswd_core::vault::cache::Cache;
use omapasswd_proto::ipc::{Role, codes};
use serde_json::{Value, json};
use support::PASSWORD;

const REUSED: &str = "Correto-Cavalo-Bateria-91";
const LEAKED: &str = "admin123";
const STRONG: &str = "q8#Vt2!pLz@4mW9xR";

#[derive(Clone, Default)]
struct Seen(Arc<Mutex<Vec<(String, HeaderMap)>>>);

impl Seen {
    fn take(&self) -> Vec<(String, HeaderMap)> {
        std::mem::take(&mut *self.0.lock().unwrap())
    }
}

/// Responde como a API: os sufixos do prefixo pedido, com preenchimento.
async fn range(State(seen): State<Seen>, Path(prefix): Path<String>, uri: Uri, headers: HeaderMap) -> String {
    seen.0.lock().unwrap().push((uri.to_string(), headers));
    let mut body = String::new();
    let (leaked_prefix, leaked_suffix) = hash_parts(LEAKED);
    if prefix == leaked_prefix {
        body.push_str(&format!("{}:4242\r\n", leaked_suffix.as_str()));
    }
    for i in 0..5 {
        body.push_str(&format!("{i:035X}:0\r\n"));
    }
    body
}

async fn fake_hibp() -> (String, Seen) {
    let seen = Seen::default();
    let app = Router::new().route("/range/{prefix}", get(range)).with_state(seen.clone());
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    (url, seen)
}

fn code(r: Result<Value, ClientError>) -> i64 {
    match r {
        Err(ClientError::Rpc(e)) => e.code,
        other => panic!("esperava erro, veio {other:?}"),
    }
}

fn login(title: &str, url: &str, password: &str, totp: bool) -> Value {
    json!({
        "title": title,
        "data": {
            "type": "login", "username": "ana@exemplo.com", "password": password,
            "urls": [{ "url": url }],
            "totp": if totp { json!("JBSWY3DPEHPK3PXP") } else { Value::Null },
        },
    })
}

fn titles(list: &Value) -> Vec<String> {
    let mut v: Vec<String> = list.as_array().unwrap().iter().map(|i| i["title"].as_str().unwrap().to_owned()).collect();
    v.sort();
    v
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn breach_check_sends_only_prefixes_and_feeds_the_watchtower() {
    unsafe { std::env::set_var("OMAPASSWD_TEST_KDF_FLOOR", "1") };
    let (hibp, seen) = fake_hibp().await;
    unsafe { std::env::set_var("OMAPASSWD_HIBP_URL", &hibp) };

    let s = support::start().await;
    let dir = tempfile::tempdir().unwrap();
    let socket = dir.path().join("rt/daemon.sock");
    let daemon = Daemon::new(dir.path().join("data"));
    tokio::spawn(server::serve(server::bind(&socket).unwrap(), daemon.clone()));
    let mut c = Client::connect(&socket, Role::Gui, "teste").await.unwrap();
    let invite = {
        let db = s.pool.get().await.unwrap();
        omapasswd_server::invites::create(&db, 3600, "teste").await.unwrap()
    };
    let req = |fp: Option<&str>| json!({ "server_url": s.url, "invite": invite, "email": "ana@exemplo.com", "password": PASSWORD, "fingerprint": fp });
    let fp = c.call("account.register", req(None)).await.unwrap()["fingerprint"].as_str().unwrap().to_owned();
    c.call("account.register", req(Some(&fp))).await.unwrap();
    let before = c.call("status", json!(null)).await.unwrap()["last_sync_at"].as_i64().unwrap();
    c.call("sync", json!(null)).await.unwrap();
    // O status guarda a hora da última sincronização (a GUI aberta depois a mostra).
    assert!(c.call("status", json!(null)).await.unwrap()["last_sync_at"].as_i64().unwrap() > before.max(0));
    let personal = c.call("vaults", json!(null)).await.unwrap()[0]["vault_id"].clone();
    let account_id = c.call("accounts", json!(null)).await.unwrap()[0]["account_id"].as_str().unwrap().to_owned();

    // Cofre de exemplo: uma senha em três sites, uma vazada e fraca, uma forte sem 2FA.
    for (title, url) in [
        ("Loja", "https://loja.exemplo.com.br"),
        ("Fórum", "https://forum.exemplo.org"),
        ("Banco", "https://banco.exemplo.net"),
    ] {
        c.call("item.save", json!({ "vault": personal, "item": login(title, url, REUSED, true) })).await.unwrap();
    }
    let router = c
        .call("item.save", json!({ "vault": personal, "item": login("Roteador", "http://192.168.0.1", LEAKED, false) }))
        .await
        .unwrap();
    let email = c
        .call(
            "item.save",
            json!({ "vault": personal, "item": login("E-mail", "https://mail.exemplo.com", STRONG, false) }),
        )
        .await
        .unwrap();

    // Força no detalhe: o daemon estima com o zxcvbn, mesmo sem revelar a senha;
    // sem senha, nada. O método `strength` serve à edição.
    let strength_of = |id: &Value| json!({ "vault": personal, "item": id });
    assert!(c.call("get", strength_of(&router["id"])).await.unwrap()["strength"].as_u64().unwrap() <= 1);
    assert_eq!(c.call("get", strength_of(&email["id"])).await.unwrap()["strength"], json!(4));
    let detail = c.call("get", strength_of(&email["id"])).await.unwrap();
    assert_eq!((detail["strength"].clone(), detail["password_length"].clone()), (json!(4), json!(17)));
    let note = c
        .call("item.save", json!({ "vault": personal, "item": { "title": "Nota", "data": { "type": "secure_note" } } }))
        .await
        .unwrap();
    assert!(c.call("get", strength_of(&note["id"])).await.unwrap()["strength"].is_null());
    // A barra lateral mostra quantos itens cada cofre tem.
    assert_eq!(c.call("vaults", json!(null)).await.unwrap()[0]["items"], json!(6));
    // O subtítulo da lista não traz segredo: de um cartão, só os 4 últimos dígitos.
    let card = json!({ "title": "Nubank", "data": { "type": "card", "number": "5555 4444 3333 4821", "brand": "Mastercard", "cvv": "123" } });
    c.call("item.save", json!({ "vault": personal, "item": card })).await.unwrap();
    let wifi =
        json!({ "title": "Casa", "data": { "type": "wifi_network", "ssid": "Casa", "password": "senha-wifi-longa" } });
    c.call("item.save", json!({ "vault": personal, "item": wifi })).await.unwrap();
    let list = c.call("list", json!({ "vault": personal })).await.unwrap();
    let detail = |title: &str| list.as_array().unwrap().iter().find(|i| i["title"] == title).unwrap()["detail"].clone();
    assert_eq!(detail("Nubank"), json!("Mastercard •••• 4821"));
    assert_eq!(detail("Casa"), json!("WPA2"));
    assert_eq!(detail("E-mail"), json!("ana@exemplo.com"));
    assert_eq!(detail("Nota"), json!(""));
    assert!(!list.to_string().contains("5555 4444"));
    let r = c.call("strength", json!({ "password": STRONG })).await.unwrap();
    assert_eq!((r["score"].clone(), r["length"].clone()), (json!(4), json!(17)));
    let r = c.call("strength", json!({ "password": "ana2024", "context": ["ana"] })).await.unwrap();
    assert!(r["score"].as_u64().unwrap() <= 1, "{r}");
    assert_eq!(code(c.call("strength", json!({})).await), codes::INVALID_PARAMS);

    // Desligada: nenhuma requisição, nem pela checagem, nem ao salvar, nem pela semanal.
    let mut settings = c.call("settings", json!(null)).await.unwrap();
    settings["breach_check"] = json!(false);
    c.call("settings.set", settings.clone()).await.unwrap();
    assert_eq!(code(c.call("watchtower.check", json!(null)).await), codes::DENIED);
    let r = c.call("watchtower.password", json!({ "password": LEAKED })).await.unwrap();
    assert_eq!(r, json!({ "breach_check": false, "count": null }));
    assert!(!watchtower::weekly_due(&daemon, accounts::now_ms()).await);
    let r = c.call("watchtower", json!(null)).await.unwrap();
    assert_eq!(r["breach_check"], json!(false));
    assert_eq!(r["breached"], json!([]));
    // A análise local funciona sem rede.
    assert_eq!(r["reused"][0]["total"], json!(3));
    assert!(seen.take().is_empty(), "nada pode sair com a checagem desligada");

    // Ligada: uma consulta por prefixo, só com o prefixo.
    settings["breach_check"] = json!(true);
    c.call("settings.set", settings).await.unwrap();
    assert!(watchtower::weekly_due(&daemon, accounts::now_ms()).await);
    let r = c.call("watchtower.check", json!(null)).await.unwrap();
    let requests = seen.take();
    assert_eq!(requests.len(), 3, "três senhas distintas, três prefixos");
    for (uri, headers) in &requests {
        let prefix = uri.strip_prefix("/range/").expect("só o caminho de faixas");
        assert_eq!(prefix.len(), 5, "{uri}");
        assert!(prefix.bytes().all(|b| b.is_ascii_hexdigit()), "{uri}");
        assert_eq!(headers.get("add-padding").unwrap(), "true");
        for h in ["authorization", "cookie", "referer"] {
            assert!(headers.get(h).is_none(), "{h}");
        }
        let raw = format!("{uri} {headers:?}");
        for secret in [REUSED, LEAKED, STRONG, "ana@exemplo.com", "exemplo", personal.as_str().unwrap(), &account_id] {
            assert!(!raw.contains(secret), "{secret} vazou: {raw}");
        }
        for pw in [REUSED, LEAKED, STRONG] {
            assert!(!raw.contains(hash_parts(pw).1.as_str()), "sufixo do hash vazou");
        }
    }
    assert_eq!(titles(&r["breached"]), ["Roteador"]);
    assert_eq!(r["breached"][0]["count"], json!(4242));
    assert_eq!(r["reused"].as_array().unwrap().len(), 1);
    assert_eq!(titles(&r["reused"][0]["items"]), ["Banco", "Fórum", "Loja"]);
    assert_eq!(titles(&r["weak"]), ["Roteador"]);
    assert_eq!(titles(&r["no_2fa"]), ["E-mail"]);
    assert_eq!(r["unchecked"], json!(0));
    assert!(r["last_check"].as_i64().is_some());
    assert!(!watchtower::weekly_due(&daemon, accounts::now_ms()).await);
    assert!(watchtower::weekly_due(&daemon, accounts::now_ms() + CACHE_TTL_MS).await);

    // Dentro dos 7 dias, o cache responde: nem a checagem nem o aviso ao salvar consultam.
    c.call("watchtower.check", json!(null)).await.unwrap();
    let r = c.call("watchtower.password", json!({ "password": LEAKED })).await.unwrap();
    assert_eq!(r["count"], json!(4242));
    assert!(seen.take().is_empty());
    // Senha nova: uma consulta, só com o prefixo dela.
    let r = c.call("watchtower.password", json!({ "password": "Outra-Senha-Nova-77" })).await.unwrap();
    assert_eq!(r["count"], json!(0));
    let requests = seen.take();
    assert_eq!(requests.len(), 1);
    assert_eq!(requests[0].0, format!("/range/{}", hash_parts("Outra-Senha-Nova-77").0));
    // `force` baixa tudo de novo.
    c.call("watchtower.check", json!({ "force": true })).await.unwrap();
    assert_eq!(seen.take().len(), 3);

    // O cache no disco não guarda prefixos nem sufixos em claro.
    let cache = Cache::open(&accounts::account_dir(&dir.path().join("data"), &account_id).join("cache.db")).unwrap();
    let rows = cache.dump_breach_rows().unwrap();
    assert_eq!(rows.len(), 4);
    let (leaked_prefix, leaked_suffix) = hash_parts(LEAKED);
    for (tag, env) in rows {
        assert_ne!(tag, leaked_prefix.as_bytes());
        assert!(!env.windows(10).any(|w| w == &leaked_suffix.as_bytes()[..10]));
    }

    // Ignorar: o roteador sai de todas as listas até a senha mudar.
    let router_ref = json!({ "vault": personal, "item": router["id"], "ignored": true });
    c.call("watchtower.ignore", router_ref).await.unwrap();
    let r = c.call("watchtower", json!(null)).await.unwrap();
    assert_eq!(titles(&r["ignored"]), ["Roteador"]);
    assert_eq!(r["breached"], json!([]));
    assert_eq!(r["weak"], json!([]));
    // Editar sem trocar a senha mantém a dispensa.
    let mut item =
        c.call("get", json!({ "vault": personal, "item": router["id"], "reveal": true })).await.unwrap()["item"]
            .clone();
    item["notes"] = json!("no armário");
    c.call("item.save", json!({ "vault": personal, "item": item.clone() })).await.unwrap();
    assert_eq!(titles(&c.call("watchtower", json!(null)).await.unwrap()["ignored"]), ["Roteador"]);
    // Trocar a senha traz o item de volta.
    item["data"]["password"] = json!("roteador");
    c.call("item.save", json!({ "vault": personal, "item": item.clone() })).await.unwrap();
    let r = c.call("watchtower", json!(null)).await.unwrap();
    assert_eq!(r["ignored"], json!([]));
    assert_eq!(titles(&r["weak"]), ["Roteador"]);
    // Voltar a mostrar desfaz a dispensa.
    c.call("watchtower.ignore", json!({ "vault": personal, "item": router["id"], "ignored": true })).await.unwrap();
    c.call("watchtower.ignore", json!({ "vault": personal, "item": router["id"], "ignored": false })).await.unwrap();
    assert_eq!(titles(&c.call("watchtower", json!(null)).await.unwrap()["weak"]), ["Roteador"]);

    // Os outros papéis não chegam à Watchtower.
    let mut cli = Client::connect(&socket, Role::Cli, "teste").await.unwrap();
    assert_eq!(code(cli.call("watchtower", json!(null)).await), codes::NOT_ALLOWED);
}
