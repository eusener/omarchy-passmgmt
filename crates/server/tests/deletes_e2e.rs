//! Exclusões entre dispositivos no `core`: a resposta perdida e a recuperação
//! das que as versões até a 0.9.0 recebiam e ignoravam.

mod common;

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use common::{TestServer, register};
use omapasswd_core::crypto::account::NewAccount;
use omapasswd_core::sync::{Api, Syncer, deletes_checked_meta};
use omapasswd_core::vault::cache::Cache;
use omapasswd_core::vault::item::{Item, ItemData};
use omapasswd_core::vault::store::VaultStore;
use tokio::io::{AsyncReadExt, AsyncWriteExt};

const ITEMS: &str = "items";

struct Device {
    store: VaultStore,
    syncer: Syncer,
}

impl Device {
    async fn sync(&mut self, now: i64) {
        self.syncer.sync(&mut self.store, now).await.unwrap();
    }
    fn titles(&self, vault: &str) -> Vec<String> {
        self.store.list_items(vault).unwrap().into_iter().map(|i| i.title.clone()).collect()
    }
    fn trash(&self, vault: &str) -> Vec<(String, i64)> {
        self.store.trash(vault).unwrap().into_iter().map(|t| (t.item.id.clone(), t.deleted_at)).collect()
    }
    fn checked(&self, vault: &str) -> Option<String> {
        self.store.cache().meta(&deletes_checked_meta(vault)).unwrap().map(|b| String::from_utf8(b).unwrap())
    }
    fn check_from(&self, vault: &str, seq: u64) {
        self.store.cache().set_meta(&deletes_checked_meta(vault), seq.to_string().as_bytes()).unwrap();
    }
    /// Desfaz o que a versão antiga não fazia: a exclusão chegou ao log e à
    /// base, mas o item ficou na lista.
    fn ignored_delete(&mut self, vault: &str, id: &str) {
        let mut s = self.store.cache().item(vault, id).unwrap();
        assert!(s.deleted_at.take().is_some(), "{id} não estava apagado");
        self.store.cache_mut().put_item(&s, 1, false).unwrap();
    }
}

fn device(base: &str, token: &str, new: &NewAccount) -> Device {
    let api = Api::new(reqwest::Client::new(), base, token);
    let syncer =
        Syncer::new(api, &new.record.account_id, new.unlocked.private.sign.clone(), new.unlocked.private.kem.clone());
    Device { store: VaultStore::new(Cache::in_memory().unwrap()), syncer }
}

fn note(id: &str, text: &str, at: i64) -> Item {
    let mut i = Item::new(id.into(), id.into(), ItemData::SecureNote, 1);
    i.notes = text.into();
    i.updated_at = at;
    i
}

/// Dois dispositivos com as mesmas notas, já sincronizadas.
async fn pair(ids: &[&str]) -> (TestServer, String, Device, Device) {
    let s = common::start().await;
    let (session, new) = register(&s, "eu@exemplo.com").await;
    let vault = new.personal_vault.vault_id.clone();
    let (mut a, mut b) = (device(&s.base, &session.session_token, &new), device(&s.base, &session.session_token, &new));
    a.sync(1).await;
    for id in ids {
        a.store.save_item(&vault, &note(id, "", 10), 10).unwrap();
    }
    a.sync(11).await;
    b.sync(12).await;
    (s, vault, a, b)
}

/// Repassa as conexões; com `lose` ligado, entrega ao servidor o POST de um
/// item e corta a conexão no lugar de devolver a resposta.
async fn losing_proxy(target: &str, lose: Arc<AtomicBool>) -> String {
    let target = target.trim_start_matches("http://").to_owned();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    tokio::spawn(async move {
        loop {
            let (mut inbound, _) = listener.accept().await.unwrap();
            let (lose, target) = (lose.clone(), target.clone());
            tokio::spawn(async move {
                let mut outbound = tokio::net::TcpStream::connect(target).await.unwrap();
                let (mut up, mut down) = (vec![0; 65536], vec![0; 65536]);
                let mut cut = false;
                loop {
                    tokio::select! {
                        n = inbound.read(&mut up) => {
                            let Ok(n @ 1..) = n else { return };
                            let head = String::from_utf8_lossy(&up[..n]);
                            cut |= lose.load(Ordering::SeqCst)
                                && head.starts_with("POST")
                                && head.lines().next().is_some_and(|l| l.contains("/items"));
                            outbound.write_all(&up[..n]).await.unwrap();
                        }
                        n = outbound.read(&mut down) => {
                            let Ok(n @ 1..) = n else { return };
                            if cut { return }
                            inbound.write_all(&down[..n]).await.unwrap();
                        }
                    }
                }
            });
        }
    });
    url
}

#[tokio::test]
async fn resposta_perdida_e_item_apagado_antes_do_proximo_sync() {
    let s = common::start().await;
    let (session, new) = register(&s, "eu@exemplo.com").await;
    let vault = new.personal_vault.vault_id.clone();
    let lose = Arc::new(AtomicBool::new(false));
    let proxied = losing_proxy(&s.base, lose.clone()).await;
    let mut a = device(&proxied, &session.session_token, &new);
    let mut b = device(&s.base, &session.session_token, &new);
    a.sync(1).await;

    a.store.save_item(&vault, &note("aviso", "", 10), 10).unwrap();
    lose.store(true, Ordering::SeqCst);
    assert!(a.syncer.sync(&mut a.store, 11).await.is_err(), "a resposta devia ter se perdido");
    lose.store(false, Ordering::SeqCst);
    b.sync(12).await;
    assert_eq!(b.titles(&vault), ["aviso"], "o servidor recebeu o item");

    a.store.trash_item(&vault, "aviso", 20).unwrap();
    a.sync(21).await;
    assert!(a.titles(&vault).is_empty(), "a versão salva não desfaz a exclusão");
    assert_eq!(a.trash(&vault).len(), 1);
    assert!(a.store.cache().outbox().unwrap().is_empty());
    b.sync(22).await;
    assert!(b.titles(&vault).is_empty());
    assert_eq!(b.trash(&vault).len(), 1);
}

#[tokio::test]
async fn exclusoes_ignoradas_voltam_do_log_sem_tocar_no_que_mudou_depois() {
    let ids = ["perdida", "restaurada", "restaurada-longe", "editada", "na-fila"];
    let (_s, vault, mut a, mut b) = pair(&ids).await;
    for id in ids {
        a.store.trash_item(&vault, id, 20).unwrap();
    }
    a.sync(21).await;
    b.sync(22).await;
    // Depois da exclusão: uma restaurada e uma editada, já baixadas aqui…
    a.store.restore_item(&vault, "restaurada", 30).unwrap();
    a.store.save_item(&vault, &note("editada", "nova", 31), 31).unwrap();
    a.sync(32).await;
    b.sync(33).await;
    // …e uma restauração que este dispositivo ainda não baixou.
    a.store.restore_item(&vault, "restaurada-longe", 40).unwrap();
    a.sync(41).await;
    // O estado de quem acabou de atualizar, com uma edição na fila.
    for id in ["perdida", "restaurada-longe", "na-fila"] {
        b.ignored_delete(&vault, id);
    }
    b.store.save_item(&vault, &note("na-fila", "daqui", 50), 50).unwrap();
    b.check_from(&vault, 0);

    let report = b.syncer.sync(&mut b.store, 60).await.unwrap();
    assert_eq!(b.trash(&vault), [("perdida".to_owned(), 21)], "a data é a da exclusão");
    assert_eq!(b.titles(&vault), ["editada", "na-fila", "restaurada", "restaurada-longe"]);
    assert_eq!(report.pushed, 1, "só a edição daqui sobe");
    assert!(b.store.cache().outbox().unwrap().is_empty());
    a.sync(61).await;
    assert_eq!(a.titles(&vault), ["editada", "na-fila", "restaurada", "restaurada-longe"]);

    // Conferido uma vez: o próximo sync não refaz nada nem gera alteração.
    let report = b.syncer.sync(&mut b.store, 62).await.unwrap();
    assert_eq!((report.pulled, report.pushed), (0, 0));
}

#[tokio::test]
async fn cofre_congelado_volta_de_versao_e_entrada_ilegivel() {
    let (_s, vault, mut a, mut b) = pair(&["um", "dois", "tres"]).await;
    for id in ["um", "dois", "tres"] {
        a.store.trash_item(&vault, id, 20).unwrap();
        a.sync(21).await;
    }
    b.sync(22).await;
    for id in ["um", "dois", "tres"] {
        b.ignored_delete(&vault, id);
    }
    let head: u64 = b.checked(&vault).unwrap().parse().unwrap();
    b.check_from(&vault, 0);

    let mut stored = b.store.cache().vault(&vault).unwrap();
    // Congelado, o cofre não muda, e a conferência espera.
    stored.frozen = true;
    b.store.cache().put_vault(&stored).unwrap();
    b.sync(30).await;
    assert_eq!(b.titles(&vault).len(), 3);
    assert_eq!(b.checked(&vault).as_deref(), Some("0"));
    stored.frozen = false;
    b.store.cache().put_vault(&stored).unwrap();

    // Volta de versão: só as exclusões depois da última conferência faltam.
    b.check_from(&vault, head - 1);
    b.sync(31).await;
    assert_eq!(b.trash(&vault).len(), 1);

    // Uma entrada ilegível não impede as outras.
    b.check_from(&vault, 0);
    b.store.cache().append_log(&vault, ITEMS, head, b"lixo").unwrap();
    b.sync(32).await;
    assert!(b.titles(&vault).is_empty());
    assert_eq!(b.checked(&vault), Some(head.to_string()));
}

#[tokio::test]
async fn um_sync_que_falha_nao_avanca_a_conferencia() {
    let (s, vault, mut a, mut b) = pair(&["aviso"]).await;
    a.store.trash_item(&vault, "aviso", 20).unwrap();
    a.sync(21).await;
    b.sync(22).await;
    b.ignored_delete(&vault, "aviso");
    b.check_from(&vault, 0);
    // O servidor não consegue ler os itens.
    let db = s.pool.get().await.unwrap();
    db.batch_execute("ALTER TABLE item_log RENAME TO item_log_fora").await.unwrap();
    assert!(b.syncer.sync(&mut b.store, 30).await.is_err());
    assert_eq!(b.titles(&vault), ["aviso"]);
    assert_eq!(b.checked(&vault).as_deref(), Some("0"));
    db.batch_execute("ALTER TABLE item_log_fora RENAME TO item_log").await.unwrap();
    b.sync(31).await;
    assert!(b.titles(&vault).is_empty());
}
