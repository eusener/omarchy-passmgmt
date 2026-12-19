//! Dispositivos, Emergency Kit e Watchtower pelo `omapasswd_core::app`.

use std::collections::HashMap;

use omapasswd_core::app::devices::{self, Kit};
use omapasswd_core::app::enroll::{self, FirstAccess, KitQr};
use omapasswd_core::app::watchtower as wt;
use omapasswd_core::app::{AccountError, DeviceFile, Error, OpenAccount, PlainSealer, now_ms, unlock_with_password};
use omapasswd_core::breach::{CACHE_TTL_MS, hash_parts};
use omapasswd_core::vault::item::{Item, ItemData, Login};
use omapasswd_test_support::{self as support, PASSWORD, TestServer};
use secrecy::SecretString;

async fn enter(s: &TestServer, email: &str, sk: &str, kind: &str) -> (tempfile::TempDir, DeviceFile, OpenAccount) {
    let dir = tempfile::tempdir().unwrap();
    let password = SecretString::from(PASSWORD);
    let req = |fp| FirstAccess {
        server_url: &s.url,
        email,
        password: &password,
        secret_key: sk,
        confirmed_fingerprint: fp,
        device_name: kind,
        device_kind: kind,
        second_factor: None,
    };
    let fp = match enroll::first_access(dir.path(), &PlainSealer, req(None)).await {
        Err(AccountError::NeedsConfirmation { fingerprint }) => fingerprint,
        other => panic!("{:?}", other.err()),
    };
    let (device, ..) = enroll::first_access(dir.path(), &PlainSealer, req(Some(&fp))).await.unwrap();
    let mut acc = unlock_with_password(dir.path(), &PlainSealer, &device, &password).unwrap();
    acc.sync().await.unwrap();
    (dir, device, acc)
}

#[tokio::test]
async fn listar_e_revogar_dispositivos() {
    let s = support::start().await;
    let new = support::register(&s, "dev@exemplo.com").await;
    let sk = new.secret_key.to_display().to_string();
    let (_d1, desk, mut desktop) = enter(&s, "dev@exemplo.com", &sk, "desktop").await;
    let (_d2, _, phone) = enter(&s, "dev@exemplo.com", &sk, "mobile").await;

    let ctx = phone.ctx().unwrap();
    let list = devices::list(&ctx).await.unwrap();
    let current: Vec<_> = list.iter().filter(|d| d.current).map(|d| d.kind.as_str()).collect();
    assert_eq!(current, ["mobile"], "o servidor marca o aparelho atual");
    assert!(list.iter().any(|d| d.device_id == desk.device_id && d.kind == "desktop"));

    assert!(matches!(devices::revoke(&ctx, &ctx.device.device_id, false).await, Err(Error::Invalid(_))));
    devices::revoke(&ctx, &desk.device_id, true).await.unwrap();
    assert!(!devices::list(&ctx).await.unwrap().iter().any(|d| d.device_id == desk.device_id));
    assert!(desktop.sync().await.is_err(), "o revogado perde a sessão");
}

#[tokio::test]
async fn emergency_kit_so_com_a_senha() {
    let s = support::start().await;
    let new = support::register(&s, "kit@exemplo.com").await;
    let sk = new.secret_key.to_display().to_string();
    let (_d, device, _) = enter(&s, "kit@exemplo.com", &sk, "mobile").await;

    assert!(matches!(Kit::with_password(&device, &SecretString::from("errada")), Err(AccountError::BadCredentials)));
    let kit = Kit::with_password(&device, &SecretString::from(PASSWORD)).unwrap();
    assert_eq!((kit.email.as_str(), kit.secret_key.as_str()), ("kit@exemplo.com", sk.as_str()));
    assert_eq!(kit.server_url, s.url);
    assert!(!kit.server_fingerprint.is_empty());
    let qr = KitQr::parse(&kit.qr()).unwrap();
    assert_eq!((qr.server_url, qr.email, qr.secret_key), (kit.server_url, kit.email, kit.secret_key));
}

/// API de senhas vazadas falsa: só conhece "senha123", vazada 42 vezes.
async fn fake_hibp() -> String {
    let (prefix, suffix) = hash_parts("senha123");
    let ranges: HashMap<String, String> =
        HashMap::from([(prefix, format!("{}:42\r\n0000000000000000000000000000000000A:1", suffix.as_str()))]);
    let app = axum::Router::new().route(
        "/range/{prefix}",
        axum::routing::get(move |axum::extract::Path(p): axum::extract::Path<String>| {
            let body = ranges.get(&p).cloned().unwrap_or_default();
            async move { body }
        }),
    );
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    url
}

fn login(title: &str, password: &str) -> Item {
    Item::new(
        String::new(),
        title.into(),
        ItemData::Login(Login { username: "eu".into(), password: password.into(), ..Default::default() }),
        0,
    )
}

#[tokio::test]
async fn watchtower_relatorio_checagem_ignorar_e_sete_dias() {
    // SAFETY: só este teste do arquivo lê a variável.
    unsafe { std::env::set_var("OMAPASSWD_HIBP_URL", fake_hibp().await) };
    let s = support::start().await;
    let new = support::register(&s, "wt@exemplo.com").await;
    let (_d, _, mut acc) = enter(&s, "wt@exemplo.com", new.secret_key.to_display().as_ref(), "mobile").await;
    let vault = acc.store.vault_ids()[0].clone();
    let banco = acc.save_item(&vault, login("Banco", "senha123")).unwrap();
    acc.save_item(&vault, login("Loja", "senha123")).unwrap();
    acc.save_item(&vault, login("Fraca", "abc")).unwrap();

    // Antes de baixar as faixas: nada vazado, itens sem checagem.
    let (_, r) = wt::report(&acc, true);
    assert!(r.breached.is_empty() && r.unchecked > 0);
    assert!(wt::weekly_due(&acc, now_ms()), "nunca checou: vencida");
    assert_eq!(r.reused.len(), 1, "senha repetida em dois itens");
    assert!(r.weak.iter().any(|w| w.item.id != banco.id));

    assert_eq!(wt::check(&acc, false).await.unwrap(), None, "checagem completa");
    let (_, r) = wt::report(&acc, true);
    assert_eq!(r.breached.len(), 2);
    assert!(r.breached.iter().all(|b| b.count == 42));
    assert_eq!(r.unchecked, 0);
    // Com a checagem desligada, o relatório não usa o cache de vazamentos.
    assert!(wt::report(&acc, false).1.breached.is_empty());

    // Regra dos 7 dias.
    let now = now_ms();
    assert!(!wt::weekly_due(&acc, now));
    assert!(wt::weekly_due(&acc, now + CACHE_TTL_MS));
    assert!(wt::prefixes_to_fetch(&acc, false, now).is_empty(), "faixas valendo");
    assert!(!wt::prefixes_to_fetch(&acc, true, now).is_empty(), "forçada baixa de novo");

    // Conferência ao salvar: do cache e pela rede.
    assert_eq!(wt::cached_password_count(&acc, "senha123", now), Some(42));
    assert_eq!(wt::check_password(&acc, "senha123").await.unwrap(), 42);
    assert_eq!(wt::check_password(&acc, "outra senha bem longa e única").await.unwrap(), 0);

    // Ignorar até a senha mudar.
    wt::ignore(&mut acc, &vault, &banco.id, true).unwrap();
    let (_, r) = wt::report(&acc, true);
    assert!(r.ignored.iter().any(|i| i.id == banco.id));
    assert!(!r.breached.iter().any(|b| b.item.id == banco.id));
    let mut changed = acc.store.get_item(&vault, &banco.id).unwrap();
    if let ItemData::Login(l) = &mut changed.data {
        l.password = "senha nova e comprida para o banco".into();
    }
    acc.save_item(&vault, changed).unwrap();
    assert!(!wt::report(&acc, true).1.ignored.iter().any(|i| i.id == banco.id), "senha mudou: volta a aparecer");
    let note = acc.save_item(&vault, Item::new(String::new(), "Nota".into(), ItemData::SecureNote, 0)).unwrap();
    assert!(matches!(wt::ignore(&mut acc, &vault, &note.id, true), Err(Error::Invalid(_))));
}
