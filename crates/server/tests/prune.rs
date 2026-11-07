//! Checkpoints, limpeza do log de itens e dispositivo novo depois da limpeza.

mod common;

use common::{PASSWORD, client, register};
use omapasswd_core::crypto::account::NewAccount;
use omapasswd_core::crypto::kdf;
use omapasswd_core::sync::{Api, Syncer};
use omapasswd_core::vault::cache::Cache;
use omapasswd_core::vault::item::{Item, ItemData, Login};
use omapasswd_core::vault::store::VaultStore;
use omapasswd_proto::api::{DeviceInfo, LoginRequest, SessionResponse};
use omapasswd_server::vaults::{PrunePolicy, prune};
use secrecy::SecretString;

const DAY: i64 = 24 * 60 * 60 * 1000;

fn now() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_millis() as i64
}

fn syncer(s: &common::TestServer, token: &str, new: &NewAccount) -> Syncer {
    Syncer::new(
        Api::new(reqwest::Client::new(), &s.base, token),
        &new.record.account_id,
        new.unlocked.private.sign.clone(),
        new.unlocked.private.kem.clone(),
    )
}

async fn login_session(s: &common::TestServer, new: &NewAccount) -> SessionResponse {
    let d = kdf::derive(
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
            auth_secret: d.auth.expose().to_vec(),
            device: DeviceInfo {
                name: "novo".into(),
                kind: "desktop".into(),
            },
        })
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap()
}

fn login(id: &str, password: &str) -> Item {
    Item::new(
        id.into(),
        id.into(),
        ItemData::Login(Login {
            password: password.into(),
            ..Default::default()
        }),
        1,
    )
}

/// a, b, a, c, c (apagado), a — com checkpoint publicado na entrada 6.
async fn populate(s: &common::TestServer) -> (NewAccount, String) {
    let (session, new) = register(s, "eu@exemplo.com").await;
    let vault = new.personal_vault.vault_id.clone();
    let mut store = VaultStore::new(Cache::in_memory().unwrap());
    let mut sy = syncer(s, &session.session_token, &new);
    sy.checkpoint_every = 6;
    sy.sync(&mut store, 1).await.unwrap();
    for (i, (id, pw)) in [("a", "1"), ("b", "b"), ("a", "2"), ("c", "c")]
        .into_iter()
        .enumerate()
    {
        store
            .save_item(&vault, &login(id, pw), 10 + i as i64)
            .unwrap();
        sy.sync(&mut store, 10 + i as i64).await.unwrap();
    }
    store.trash_item(&vault, "c", 20).unwrap();
    sy.sync(&mut store, 20).await.unwrap();
    store.save_item(&vault, &login("a", "3"), 21).unwrap();
    sy.sync(&mut store, 21).await.unwrap();
    (new, vault)
}

async fn log_seqs(s: &common::TestServer, vault: &str) -> Vec<i64> {
    let c = s.pool.get().await.unwrap();
    c.query(
        "SELECT seq FROM item_log WHERE vault_id = $1 ORDER BY seq",
        &[&vault],
    )
    .await
    .unwrap()
    .iter()
    .map(|r| r.get(0))
    .collect()
}

#[tokio::test]
async fn prune_respects_the_clock_and_new_device_verifies_from_checkpoint() {
    let s = common::start().await;
    let (new, vault) = populate(&s).await;
    assert_eq!(log_seqs(&s, &vault).await, vec![1, 2, 3, 4, 5, 6]);
    let c = s.pool.get().await.unwrap();
    let cps: i64 = c
        .query_one(
            "SELECT count(*) FROM checkpoints WHERE vault_id = $1",
            &[&vault],
        )
        .await
        .unwrap()
        .get(0);
    assert_eq!(cps, 1, "checkpoint publicado na entrada 6");

    // Hoje: com a política padrão (50 revisões, lixeira de 30 dias) nada sai.
    assert_eq!(
        prune(&s.pool, now(), PrunePolicy::default()).await.unwrap(),
        0
    );
    // Daqui a 31 dias, o item apagado some; com 1 revisão por item, as antigas também.
    let policy = PrunePolicy {
        keep_revisions: 1,
        ..PrunePolicy::default()
    };
    let removed = prune(&s.pool, now() + 31 * DAY, policy).await.unwrap();
    assert_eq!(removed, 4);
    assert_eq!(
        log_seqs(&s, &vault).await,
        vec![2, 6],
        "sobram b e a versão atual de a"
    );

    // Um dispositivo novo verifica pelo checkpoint e recebe o estado certo.
    let session = login_session(&s, &new).await;
    let mut store = VaultStore::new(Cache::in_memory().unwrap());
    let mut sy = syncer(&s, &session.session_token, &new);
    sy.sync(&mut store, 100).await.unwrap();
    let items = store.list_items(&vault).unwrap();
    let mut ids: Vec<_> = items.iter().map(|i| i.id.clone()).collect();
    ids.sort();
    assert_eq!(ids, ["a", "b"]);
    let a = store.get_item(&vault, "a").unwrap();
    assert!(matches!(&a.data, ItemData::Login(l) if l.password == "3"));
}

#[tokio::test]
async fn conflict_revisions_survive_pruning_for_90_days() {
    let s = common::start().await;
    let (_, vault) = populate(&s).await;
    let c = s.pool.get().await.unwrap();
    // Marca a primeira revisão de "a" como perdedora de conflito.
    c.execute(
        "UPDATE item_log SET conflict = true WHERE vault_id = $1 AND seq = 1",
        &[&vault],
    )
    .await
    .unwrap();
    let policy = PrunePolicy {
        keep_revisions: 1,
        ..PrunePolicy::default()
    };
    prune(&s.pool, now() + 31 * DAY, policy).await.unwrap();
    assert!(
        log_seqs(&s, &vault).await.contains(&1),
        "conflito com menos de 90 dias fica"
    );
    prune(&s.pool, now() + 91 * DAY, policy).await.unwrap();
    assert!(!log_seqs(&s, &vault).await.contains(&1));
}
