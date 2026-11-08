//! Compartilhamento de ponta a ponta: contas diferentes, cada uma com o
//! próprio cache e o `Syncer` real, falando com o servidor de teste.

mod common;

use common::register;
use omapasswd_core::crypto::account::{AccountPublicKeys, NewAccount};
use omapasswd_core::sync::{Api, SyncError, Syncer, load_contacts, save_contacts};
use omapasswd_core::vault::cache::Cache;
use omapasswd_core::vault::item::{Item, ItemData, Login};
use omapasswd_core::vault::members::{MemberEntry, MemberOp, Permission};
use omapasswd_core::vault::store::VaultStore;
use omapasswd_proto::api::AppendMemberEntry;

struct Person {
    new: NewAccount,
    email: String,
    token: String,
    store: VaultStore,
    syncer: Syncer,
}

impl Person {
    fn id(&self) -> String {
        self.new.record.account_id.clone()
    }

    fn public(&self) -> AccountPublicKeys {
        self.new.unlocked.public.clone()
    }

    /// Confere e fixa outra conta, como a GUI faz depois de mostrar a
    /// impressão digital.
    fn pin(&mut self, other: &Person) {
        let mut c = load_contacts(&self.store);
        c.pin(&other.id(), &other.email, &other.public().to_bytes(), 1);
        save_contacts(&self.store, &c).unwrap();
    }

    async fn sync(&mut self) -> omapasswd_core::sync::SyncReport {
        self.syncer.sync(&mut self.store, 10).await.unwrap()
    }

    async fn share(&mut self, vault: &str, with: &Person, permission: Permission) {
        let (id, keys) = (with.id(), with.public());
        self.syncer
            .change(&mut self.store, vault, 10, move |d, key| {
                d.add_member(&id, &keys, permission, key)?;
                Ok(())
            })
            .await
            .unwrap();
    }

    async fn remove(&mut self, vault: &str, who: &Person) {
        let id = who.id();
        self.syncer
            .change(&mut self.store, vault, 10, move |d, key| {
                d.remove_member(&id, key)?;
                Ok(())
            })
            .await
            .unwrap();
    }

    fn save(&mut self, vault: &str, id: &str, password: &str) {
        let item = Item::new(
            id.into(),
            id.into(),
            ItemData::Login(Login { username: "eu".into(), password: password.into(), ..Default::default() }),
            1,
        );
        self.store.save_item(vault, &item, 5).unwrap();
    }

    fn password(&self, vault: &str, id: &str) -> Option<String> {
        match &self.store.get_item(vault, id).ok()?.data {
            ItemData::Login(l) => Some(l.password.clone()),
            _ => None,
        }
    }
}

async fn person(s: &common::TestServer, email: &str) -> Person {
    let (session, new) = register(s, email).await;
    let api = Api::new(reqwest::Client::new(), &s.base, &session.session_token);
    let syncer =
        Syncer::new(api, &new.record.account_id, new.unlocked.private.sign.clone(), new.unlocked.private.kem.clone());
    let mut p = Person {
        new,
        email: email.into(),
        token: session.session_token,
        store: VaultStore::new(Cache::in_memory().unwrap()),
        syncer,
    };
    p.sync().await;
    p
}

#[tokio::test]
async fn shared_vault_reaches_members_and_removal_rotates_the_key() {
    let s = common::start().await;
    let mut ana = person(&s, "ana@exemplo.com").await;
    let mut bia = person(&s, "bia@exemplo.com").await;
    let mut caio = person(&s, "caio@exemplo.com").await;

    let familia = ana.syncer.create_vault(&mut ana.store, "Família", 10).await.unwrap();
    ana.save(&familia, "netflix", "n1");
    ana.sync().await;
    // A Ana confere a Bia pela busca do servidor e compartilha.
    let found = ana.syncer.api().lookup(&["bia@exemplo.com".into()], &[]).await.unwrap();
    assert_eq!(found[0].public_keys, bia.public().to_bytes());
    ana.pin(&bia);
    ana.share(&familia, &bia, Permission::Write).await;
    ana.pin(&caio);
    ana.share(&familia, &caio, Permission::Write).await;

    // Sem conferir quem criou o cofre, a Bia não o vê.
    let r = bia.sync().await;
    assert_eq!(r.pending_shares.len(), 1);
    assert_eq!(r.pending_shares[0].creator, ana.id());
    assert!(bia.store.cache().vault(&familia).is_err());
    bia.pin(&ana);
    let r = bia.sync().await;
    assert!(r.pending_shares.is_empty());
    assert_eq!(bia.store.vault_name(&familia).unwrap(), "Família");
    assert_eq!(bia.password(&familia, "netflix").as_deref(), Some("n1"));

    // O Caio deixa uma edição pendente, feita antes da rotação.
    caio.pin(&ana);
    caio.sync().await;
    caio.save(&familia, "wifi", "w1");

    // A Ana remove a Bia: a época passa a 1 e a Bia perde o cofre.
    ana.remove(&familia, &bia).await;
    assert_eq!(ana.store.current_key(&familia).unwrap().0, 1);
    ana.save(&familia, "banco", "b1");
    ana.sync().await;
    let r = bia.sync().await;
    assert_eq!(r.removed_vaults, vec![familia.clone()]);
    assert!(bia.store.get_item(&familia, "netflix").is_err());

    // A pendência do Caio é recifrada na época nova e chega à Ana; ele lê o
    // item novo e continua lendo o antigo.
    let r = caio.sync().await;
    assert_eq!(r.pushed, 1);
    assert_eq!(caio.password(&familia, "banco").as_deref(), Some("b1"));
    assert_eq!(caio.password(&familia, "netflix").as_deref(), Some("n1"));
    assert_eq!(caio.store.cache().item(&familia, "wifi").unwrap().epoch, 1);
    ana.sync().await;
    assert_eq!(ana.password(&familia, "wifi").as_deref(), Some("w1"));
}

#[tokio::test]
async fn oldest_writer_promotes_itself_when_the_manager_is_deleted() {
    let s = common::start().await;
    let mut ana = person(&s, "ana@exemplo.com").await;
    let mut bia = person(&s, "bia@exemplo.com").await;
    let mut caio = person(&s, "caio@exemplo.com").await;
    let familia = ana.syncer.create_vault(&mut ana.store, "Família", 10).await.unwrap();
    ana.share(&familia, &bia, Permission::Write).await;
    ana.share(&familia, &caio, Permission::Write).await;
    for p in [&mut bia, &mut caio] {
        p.pin(&ana);
        p.sync().await;
    }

    omapasswd_server::admin::delete_account(&s.pool, &ana.id()).await.unwrap();
    // O Caio não é o mais antigo: não faz nada.
    let r = caio.sync().await;
    assert!(r.promotions.is_empty());
    // A Bia se promove e rotaciona.
    let r = bia.sync().await;
    assert_eq!(r.promotions.len(), 1);
    assert_eq!(r.promotions[0].account_id, bia.id());
    assert_eq!(r.promotions[0].departed, vec![ana.id()]);
    assert_eq!(bia.store.current_key(&familia).unwrap().0, 1);
    // O Caio vê a promoção em destaque e recebe a época nova.
    let r = caio.sync().await;
    assert_eq!(r.promotions.len(), 1);
    assert_eq!(caio.store.current_key(&familia).unwrap().0, 1);
    assert_eq!(caio.store.vault_name(&familia).unwrap(), "Família");
}

#[tokio::test]
async fn promotion_is_refused_while_the_manager_still_exists() {
    let s = common::start().await;
    let mut ana = person(&s, "ana@exemplo.com").await;
    let mut bia = person(&s, "bia@exemplo.com").await;
    let mut caio = person(&s, "caio@exemplo.com").await;
    let familia = ana.syncer.create_vault(&mut ana.store, "Família", 10).await.unwrap();
    ana.share(&familia, &bia, Permission::Write).await;
    ana.share(&familia, &caio, Permission::Write).await;
    for p in [&mut bia, &mut caio] {
        p.pin(&ana);
        p.sync().await;
    }

    // O servidor mente: tira a Ana da própria visão de membros.
    let db = s.pool.get().await.unwrap();
    db.execute("DELETE FROM vault_members WHERE vault_id = $1 AND account_id = $2", &[&familia, &ana.id()])
        .await
        .unwrap();
    // O cliente da Bia confere que a Ana existe e não se promove.
    assert!(bia.sync().await.promotions.is_empty());

    // Uma promoção enviada mesmo assim (cliente adulterado) é recusada pelo Caio.
    let log = bia.syncer.members(&familia).unwrap().current().clone();
    let promote = MemberEntry::sign(
        &bia.new.unlocked.private.sign,
        &familia,
        log.head_seq + 1,
        log.head_hash,
        &bia.id(),
        11,
        log.effective_after_item_seq,
        MemberOp::PromoteOnOrphan { departed: vec![ana.id()] },
    )
    .unwrap();
    let r = reqwest::Client::new()
        .post(format!("{}/v1/vaults/{familia}/members", s.base))
        .bearer_auth(&bia.token)
        .json(&AppendMemberEntry { entry: serde_json::to_vec(&promote).unwrap() })
        .send()
        .await
        .unwrap();
    assert_eq!(r.status(), 201);
    let err = caio.syncer.sync(&mut caio.store, 12).await.unwrap_err();
    assert!(matches!(err, SyncError::Integrity { ref vault, .. } if vault == &familia), "{err}");
    assert!(caio.store.cache().vault(&familia).unwrap().frozen);
}
