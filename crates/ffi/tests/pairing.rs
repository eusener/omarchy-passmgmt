//! O pareamento por QR registra a comparação de cabeças entre os dois
//! aparelhos (tarefa 5.5): o desktop manda as suas na carga do pareamento, e
//! o celular as compara depois do primeiro sync.

mod common;

use common::{Phone, core_login, desktop, done_email, eventually};
use omapasswd_core::vault::fork;
use omapasswd_ffi::SyncStatus;
use omapasswd_test_support::{self as support, PASSWORD, offer_pairing};

#[tokio::test(flavor = "multi_thread")]
async fn pareamento_registra_a_comparacao_e_detecta_o_fork() {
    let s = support::start().await;
    let new = support::register(&s, "par@exemplo.com").await;
    let sk = new.secret_key.to_display().to_string();
    let (_dd, mut desk) = desktop(&s, "par@exemplo.com", &sk).await;
    let vault = desk.store.vault_ids()[0].clone();
    desk.save_item(&vault, core_login("Banco", "s3nha")).unwrap();
    desk.sync().await.unwrap();
    let heads = fork::local_heads(desk.store.cache());
    assert_eq!(heads.len(), 1, "uma cabeça por cofre");

    // Cabeças consistentes: o celular registra a comparação.
    let (client, _) = desk.ctx().unwrap().client().await.unwrap();
    let qr = offer_pairing(&desk.device, &desk.unlocked, client.clone(), heads.clone()).await;
    let p = Phone::new();
    p.client.pair_join(qr).await.unwrap();
    let out = p.client.clone().enter_paired(PASSWORD.into(), "Pixel".into()).await.unwrap();
    assert_eq!(done_email(&out), "par@exemplo.com");
    eventually(10, "primeiro sync", || async { p.events.saw(SyncStatus::Idle) }).await;
    let integrity = p.client.integrity().await.unwrap();
    let v = integrity.vaults.iter().find(|v| v.vault_id == vault).unwrap();
    assert!(v.last_compared.is_some(), "comparação registrada no pareamento");
    assert!(!v.needs_comparison);
    assert!(v.fork.is_none() && !v.frozen);

    // O servidor mostrou ao desktop outra história para o mesmo número: fork.
    let h = &heads[0];
    let forged = s.identity.sign_head(&h.vault_id, &h.log, h.seq, &[9; 32]).unwrap();
    let qr = offer_pairing(&desk.device, &desk.unlocked, client, vec![forged]).await;
    let p2 = Phone::new();
    p2.client.pair_join(qr).await.unwrap();
    p2.client.clone().enter_paired(PASSWORD.into(), "Pixel 2".into()).await.unwrap();
    eventually(10, "primeiro sync", || async { p2.events.saw(SyncStatus::Idle) }).await;
    let integrity = p2.client.integrity().await.unwrap();
    let v = integrity.vaults.iter().find(|v| v.vault_id == vault).unwrap();
    assert!(v.frozen, "o cofre congela");
    assert!(v.fork.is_some(), "com a prova");
    assert!(v.last_compared.is_none());
}
