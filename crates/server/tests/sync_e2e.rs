//! Sincronização de ponta a ponta: dois dispositivos da mesma conta, cada um
//! com o próprio cache, falando com o servidor de teste.

mod common;

use common::{PASSWORD, client, register};
use omapasswd_core::crypto::account::NewAccount;
use omapasswd_core::crypto::kdf;
use omapasswd_core::sync::{Api, Syncer};
use omapasswd_core::vault::cache::Cache;
use omapasswd_core::vault::item::{Item, ItemData, Login};
use omapasswd_core::vault::store::VaultStore;
use omapasswd_proto::api::{DeviceInfo, LoginRequest, SessionResponse};
use secrecy::SecretString;

struct Device {
    store: VaultStore,
    syncer: Syncer,
}

fn device(s: &common::TestServer, token: &str, new: &NewAccount) -> Device {
    let api = Api::new(reqwest::Client::new(), &s.base, token);
    let syncer =
        Syncer::new(api, &new.record.account_id, new.unlocked.private.sign.clone(), new.unlocked.private.kem.clone());
    Device { store: VaultStore::new(Cache::in_memory().unwrap()), syncer }
}

async fn second_session(s: &common::TestServer, new: &NewAccount) -> SessionResponse {
    let derived = kdf::derive(
        &SecretString::from(PASSWORD),
        &new.secret_key,
        &new.record.kdf_salt,
        &new.record.kdf_params,
        new.record.account_id.as_bytes(),
    )
    .unwrap();
    client()
        .post(format!("{}/v1/login", s.base))
        .json(&LoginRequest {
            email: "eu@exemplo.com".into(),
            auth_secret: derived.auth.expose().to_vec(),
            device: DeviceInfo { name: "notebook".into(), kind: "desktop".into() },
            second_factor: None,
        })
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap()
}

fn login(id: &str, password: &str, notes: &str, at: i64) -> Item {
    let mut i = Item::new(
        id.into(),
        "Banco".into(),
        ItemData::Login(Login { username: "eu".into(), password: password.into(), ..Default::default() }),
        1,
    );
    i.notes = notes.into();
    i.updated_at = at;
    i
}

fn password(i: &Item) -> String {
    match &i.data {
        ItemData::Login(l) => l.password.clone(),
        _ => panic!(),
    }
}

#[tokio::test]
async fn offline_edit_reaches_the_other_device() {
    let s = common::start().await;
    let (session, new) = register(&s, "eu@exemplo.com").await;
    let vault = new.personal_vault.vault_id.clone();
    let mut desktop = device(&s, &session.session_token, &new);
    desktop.syncer.sync(&mut desktop.store, 1).await.unwrap();

    // Edita offline: fica pendente na fila.
    desktop.store.save_item(&vault, &login("banco", "s3nha", "", 10), 10).unwrap();
    assert!(desktop.store.is_pending(&vault, "banco").unwrap());

    // Reconecta: envia.
    let report = desktop.syncer.sync(&mut desktop.store, 11).await.unwrap();
    assert_eq!(report.pushed, 1);
    assert!(!desktop.store.is_pending(&vault, "banco").unwrap());
    assert!(desktop.store.cache().outbox().unwrap().is_empty());

    // O notebook, com outra sessão e cache vazio, recebe o item.
    let laptop_session = second_session(&s, &new).await;
    let mut laptop = device(&s, &laptop_session.session_token, &new);
    let report = laptop.syncer.sync(&mut laptop.store, 12).await.unwrap();
    assert_eq!(report.pulled, 1);
    assert_eq!(password(&laptop.store.get_item(&vault, "banco").unwrap()), "s3nha");

    // Sincronizar de novo não traz nada repetido.
    let report = laptop.syncer.sync(&mut laptop.store, 13).await.unwrap();
    assert_eq!((report.pulled, report.pushed), (0, 0));
}

#[tokio::test]
async fn different_fields_edited_offline_are_merged() {
    let s = common::start().await;
    let (session, new) = register(&s, "eu@exemplo.com").await;
    let vault = new.personal_vault.vault_id.clone();
    let mut desktop = device(&s, &session.session_token, &new);
    let laptop_session = second_session(&s, &new).await;
    let mut laptop = device(&s, &laptop_session.session_token, &new);

    desktop.syncer.sync(&mut desktop.store, 1).await.unwrap();
    desktop.store.save_item(&vault, &login("banco", "velha", "", 10), 10).unwrap();
    desktop.syncer.sync(&mut desktop.store, 11).await.unwrap();
    laptop.syncer.sync(&mut laptop.store, 12).await.unwrap();

    // Desktop troca a senha; notebook, offline, troca as notas.
    desktop.store.save_item(&vault, &login("banco", "nova", "", 20), 20).unwrap();
    laptop.store.save_item(&vault, &login("banco", "velha", "anotação", 25), 25).unwrap();
    desktop.syncer.sync(&mut desktop.store, 21).await.unwrap();
    let report = laptop.syncer.sync(&mut laptop.store, 26).await.unwrap();
    assert_eq!(report.conflicts, 0);

    let merged = laptop.store.get_item(&vault, "banco").unwrap();
    assert_eq!(password(&merged), "nova");
    assert_eq!(merged.notes, "anotação");
    assert!(!merged.conflict_resolved);

    // O desktop recebe o resultado do merge.
    desktop.syncer.sync(&mut desktop.store, 30).await.unwrap();
    let on_desktop = desktop.store.get_item(&vault, "banco").unwrap();
    assert_eq!(password(&on_desktop), "nova");
    assert_eq!(on_desktop.notes, "anotação");
}

#[tokio::test]
async fn same_field_conflict_keeps_the_loser_in_history() {
    let s = common::start().await;
    let (session, new) = register(&s, "eu@exemplo.com").await;
    let vault = new.personal_vault.vault_id.clone();
    let mut desktop = device(&s, &session.session_token, &new);
    let laptop_session = second_session(&s, &new).await;
    let mut laptop = device(&s, &laptop_session.session_token, &new);

    desktop.syncer.sync(&mut desktop.store, 1).await.unwrap();
    desktop.store.save_item(&vault, &login("banco", "velha", "", 10), 10).unwrap();
    desktop.syncer.sync(&mut desktop.store, 11).await.unwrap();
    laptop.syncer.sync(&mut laptop.store, 12).await.unwrap();

    // Os dois trocam a senha offline; a do notebook é mais recente.
    desktop.store.save_item(&vault, &login("banco", "do-desktop", "", 20), 20).unwrap();
    laptop.store.save_item(&vault, &login("banco", "do-notebook", "", 30), 30).unwrap();
    desktop.syncer.sync(&mut desktop.store, 21).await.unwrap();
    let report = laptop.syncer.sync(&mut laptop.store, 31).await.unwrap();
    assert_eq!(report.conflicts, 1);

    let item = laptop.store.get_item(&vault, "banco").unwrap();
    assert_eq!(password(&item), "do-notebook");
    assert!(item.conflict_resolved, "o item mostra o aviso de conflito resolvido");
    let history = laptop.store.history(&vault, "banco").unwrap();
    assert!(
        history.iter().any(|r| r.conflict && password(&r.item) == "do-desktop"),
        "a senha perdedora fica no histórico"
    );
}

#[tokio::test]
async fn connected_device_is_notified_after_another_pushes() {
    let s = common::start().await;
    let (session, new) = register(&s, "eu@exemplo.com").await;
    let vault = new.personal_vault.vault_id.clone();
    let mut desktop = device(&s, &session.session_token, &new);
    desktop.syncer.sync(&mut desktop.store, 1).await.unwrap();
    let laptop_session = second_session(&s, &new).await;

    // O notebook fica esperando aviso.
    let api = Api::new(reqwest::Client::new(), &s.base, &laptop_session.session_token);
    let waiting = tokio::spawn(async move { api.wait_for_change(std::time::Duration::from_secs(10)).await });
    tokio::time::sleep(std::time::Duration::from_millis(300)).await;

    let started = std::time::Instant::now();
    desktop.store.save_item(&vault, &login("banco", "s", "", 10), 10).unwrap();
    desktop.syncer.sync(&mut desktop.store, 11).await.unwrap();
    let wake = waiting.await.unwrap();
    assert_eq!(wake, omapasswd_core::sync::Wake::Changed(vault));
    assert!(started.elapsed().as_secs() < 3, "aviso em segundos");
}

#[tokio::test]
async fn without_notifications_the_client_polls() {
    let s = common::start_with(|mut st| {
        st.events = None;
        st
    })
    .await;
    let (session, new) = register(&s, "eu@exemplo.com").await;
    let vault = new.personal_vault.vault_id.clone();
    let mut desktop = device(&s, &session.session_token, &new);
    desktop.syncer.sync(&mut desktop.store, 1).await.unwrap();
    let laptop_session = second_session(&s, &new).await;
    let mut laptop = device(&s, &laptop_session.session_token, &new);
    laptop.syncer.sync(&mut laptop.store, 2).await.unwrap();

    desktop.store.save_item(&vault, &login("banco", "s", "", 10), 10).unwrap();
    desktop.syncer.sync(&mut desktop.store, 11).await.unwrap();

    let api = Api::new(reqwest::Client::new(), &s.base, &laptop_session.session_token);
    let sync_loop = omapasswd_core::sync::SyncLoop { poll_interval: std::time::Duration::from_millis(200) };
    let (wake, report) = sync_loop.tick(&api, &mut laptop.syncer, &mut laptop.store, || 12).await.unwrap();
    assert_eq!(wake, omapasswd_core::sync::Wake::Unavailable);
    assert_eq!(report.pulled, 1);
    assert_eq!(password(&laptop.store.get_item(&vault, "banco").unwrap()), "s");
}

#[tokio::test]
async fn outdated_client_keeps_working_offline_and_sends_nothing() {
    let s = common::start_with(|mut st| {
        st.min_client_version = "99.0.0".into();
        st
    })
    .await;
    let (session, new) = register(&s, "eu@exemplo.com").await;
    let mut desktop = device(&s, &session.session_token, &new);
    // Cofre local criado offline (o cliente ainda não sincronizou).
    desktop
        .store
        .create_vault("local", "Local", omapasswd_core::crypto::SymmetricKey::generate().unwrap(), None)
        .unwrap();
    desktop.store.save_item("local", &login("banco", "s", "", 10), 10).unwrap();

    let err = desktop.syncer.sync(&mut desktop.store, 11).await.unwrap_err();
    assert!(
        matches!(err, omapasswd_core::sync::SyncError::ClientOutdated { ref required } if required == "99.0.0"),
        "{err}"
    );
    assert!(err.to_string().contains("atualize o omapasswd"));
    // Nada foi perdido nem enviado: o item segue legível e na fila.
    assert_eq!(password(&desktop.store.get_item("local", "banco").unwrap()), "s");
    assert_eq!(desktop.store.cache().outbox().unwrap().len(), 1);
    let c = s.pool.get().await.unwrap();
    let n: i64 = c.query_one("SELECT count(*) FROM item_log", &[]).await.unwrap().get(0);
    assert_eq!(n, 0);
}

#[tokio::test]
async fn devices_show_the_same_integrity_code() {
    let s = common::start().await;
    let (session, new) = register(&s, "eu@exemplo.com").await;
    let vault = new.personal_vault.vault_id.clone();
    let mut desktop = device(&s, &session.session_token, &new);
    desktop.syncer.sync(&mut desktop.store, 1).await.unwrap();
    desktop.store.save_item(&vault, &login("banco", "s", "", 10), 10).unwrap();
    desktop.syncer.sync(&mut desktop.store, 11).await.unwrap();
    let laptop_session = second_session(&s, &new).await;
    let mut laptop = device(&s, &laptop_session.session_token, &new);
    laptop.syncer.sync(&mut laptop.store, 12).await.unwrap();
    assert_eq!(desktop.syncer.integrity_codes(), laptop.syncer.integrity_codes());
}

#[tokio::test]
async fn pinned_client_stores_signed_heads_and_rejects_a_foreign_key() {
    let identity = omapasswd_server::identity::Identity::ephemeral();
    identity.observe(b"cert");
    let doc = identity.document().unwrap();
    let server_key = omapasswd_core::crypto::sign::SigningPublicKey::from_bytes(&doc.public_key).unwrap();
    let s = common::start_with({
        let identity = identity.clone();
        move |mut st| {
            st.identity = identity;
            st
        }
    })
    .await;
    let (session, new) = register(&s, "eu@exemplo.com").await;
    let vault = new.personal_vault.vault_id.clone();

    let mut desktop = device(&s, &session.session_token, &new);
    desktop.syncer.pin_server_key(server_key);
    desktop.store.create_vault("tmp", "t", omapasswd_core::crypto::SymmetricKey::generate().unwrap(), None).unwrap();
    desktop.syncer.sync(&mut desktop.store, 1).await.unwrap();
    desktop.store.save_item(&vault, &login("banco", "s", "", 10), 10).unwrap();
    desktop.syncer.sync(&mut desktop.store, 11).await.unwrap();
    let (seq, _, _) = desktop.store.cache().latest_server_head(&vault, "items").unwrap().unwrap();
    assert_eq!(seq, 1, "cabeça assinada guardada");
    assert!(desktop.store.cache().latest_server_head(&vault, "members").unwrap().is_some());

    // Um cliente que fixou outra chave recusa as respostas e congela o cofre.
    let laptop_session = second_session(&s, &new).await;
    let mut laptop = device(&s, &laptop_session.session_token, &new);
    laptop
        .syncer
        .pin_server_key(omapasswd_core::crypto::server_identity::ServerIdentity::generate().unwrap().public_key());
    let err = laptop.syncer.sync(&mut laptop.store, 12).await.unwrap_err();
    assert!(matches!(err, omapasswd_core::sync::SyncError::Integrity { .. }), "{err}");
    assert!(
        laptop.store.cache().vault(&vault).map(|v| v.frozen).unwrap_or(false)
            || laptop.store.cache().vault(&vault).is_err()
    );
}

#[tokio::test]
async fn keys_are_restored_offline_from_the_cache() {
    let s = common::start().await;
    let (session, new) = register(&s, "eu@exemplo.com").await;
    let vault = new.personal_vault.vault_id.clone();
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("cache.db");
    {
        let mut store = VaultStore::new(Cache::open(&path).unwrap());
        let mut sy = Syncer::new(
            Api::new(reqwest::Client::new(), &s.base, &session.session_token),
            &new.record.account_id,
            new.unlocked.private.sign.clone(),
            new.unlocked.private.kem.clone(),
        );
        sy.sync(&mut store, 1).await.unwrap();
        store.save_item(&vault, &login("banco", "s", "", 10), 10).unwrap();
        sy.sync(&mut store, 11).await.unwrap();
    }
    // Novo processo, sem rede: só o cache e as chaves da conta.
    let mut store = VaultStore::new(Cache::open(&path).unwrap());
    let opened = omapasswd_core::sync::restore_keys(
        &mut store,
        &new.record.account_id,
        &new.unlocked.public.sign,
        &new.unlocked.private.kem,
    )
    .unwrap();
    assert_eq!(opened, vec![vault.clone()]);
    assert_eq!(password(&store.get_item(&vault, "banco").unwrap()), "s");
}

#[tokio::test]
async fn clock_skew_comes_from_the_server_date_header() {
    let s = common::start().await;
    let (session, new) = register(&s, "eu@exemplo.com").await;
    let mut d = device(&s, &session.session_token, &new);
    let real = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_millis() as i64;

    // Relógio injetado 2 minutos adiantado: o desvio aparece e merece aviso.
    let r = d.syncer.sync(&mut d.store, real + 120_000).await.unwrap();
    let skew = r.clock_skew.expect("o servidor manda Date");
    assert!((118..=122).contains(&skew), "{skew}");
    assert!(omapasswd_core::vault::totp::skew_matters(skew));

    // Relógio certo: nada a avisar.
    let r = d.syncer.sync(&mut d.store, real).await.unwrap();
    assert!(!omapasswd_core::vault::totp::skew_matters(r.clock_skew.unwrap()));
}
