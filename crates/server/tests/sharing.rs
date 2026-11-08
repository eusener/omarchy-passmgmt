//! Compartilhamento no servidor: busca de contas, entregas, remoção que
//! encerra a época e promoção de cofre órfão.

mod common;

use common::{client, register};
use omapasswd_core::crypto::SymmetricKey;
use omapasswd_core::crypto::account::NewAccount;
use omapasswd_core::vault::grants::VaultGrant;
use omapasswd_core::vault::itemlog::{ItemChange, ItemEntry};
use omapasswd_core::vault::members::{MemberEntry, MemberOp, Permission};
use omapasswd_proto::api::{
    AccountLookup, AccountLookupResponse, AppendMemberEntry, EpochConflict, GrantList, ItemRecord, PutGrant,
    SessionResponse,
};

/// Uma conta de teste com a sessão e o estado local do log de membros do
/// cofre Pessoal do dono (que os testes usam como cofre compartilhado).
struct Owner {
    session: SessionResponse,
    new: NewAccount,
    last: MemberEntry,
    item_head: (u64, [u8; 32]),
}

impl Owner {
    fn vault(&self) -> String {
        self.new.personal_vault.vault_id.clone()
    }

    fn entry(&self, op: MemberOp, item_head_seq: u64) -> MemberEntry {
        MemberEntry::sign(
            &self.new.unlocked.private.sign,
            &self.vault(),
            self.last.seq + 1,
            self.last.hash(),
            &self.new.record.account_id,
            1,
            item_head_seq,
            op,
        )
        .unwrap()
    }

    async fn post(&mut self, s: &common::TestServer, e: MemberEntry) -> u16 {
        let status = post_member(s, &self.session.session_token, &self.vault(), &e).await;
        if status == 201 {
            self.last = e;
        }
        status
    }

    async fn push_item(&mut self, s: &common::TestServer, epoch: u32) -> reqwest::Response {
        let change = ItemChange {
            vault_id: self.vault(),
            item_id: format!("item-{}", self.item_head.0 + 1),
            rev: 1,
            epoch,
            author: self.new.record.account_id.clone(),
            timestamp: 1,
            deleted: false,
            conflict: false,
            envelope: b"cifrado".to_vec(),
        };
        let e =
            ItemEntry::sign(&self.new.unlocked.private.sign, &change, self.item_head.0 + 1, self.item_head.1).unwrap();
        let r = client()
            .post(format!("{}/v1/vaults/{}/items", s.base, self.vault()))
            .bearer_auth(&self.session.session_token)
            .json(&ItemRecord { entry: serde_json::to_vec(&e).unwrap(), envelope: b"cifrado".to_vec() })
            .send()
            .await
            .unwrap();
        if r.status() == 201 {
            self.item_head = (e.seq, e.hash());
        }
        r
    }

    fn grant(&self, to: &NewAccount, epoch: u32) -> VaultGrant {
        VaultGrant::issue(
            &self.new.unlocked.private.sign,
            &self.new.record.account_id,
            &to.record.account_id,
            &to.unlocked.public.kem,
            &self.vault(),
            epoch,
            &SymmetricKey::generate().unwrap(),
        )
        .unwrap()
    }
}

async fn owner(s: &common::TestServer, email: &str) -> Owner {
    let (session, new) = register(s, email).await;
    let last = new.personal_vault.genesis.clone();
    Owner { session, new, last, item_head: (0, [0; 32]) }
}

async fn post_member(s: &common::TestServer, token: &str, vault: &str, e: &MemberEntry) -> u16 {
    client()
        .post(format!("{}/v1/vaults/{vault}/members", s.base))
        .bearer_auth(token)
        .json(&AppendMemberEntry { entry: serde_json::to_vec(e).unwrap() })
        .send()
        .await
        .unwrap()
        .status()
        .as_u16()
}

async fn put_grant(s: &common::TestServer, token: &str, vault: &str, g: &VaultGrant) -> u16 {
    client()
        .put(format!("{}/v1/vaults/{vault}/grants", s.base))
        .bearer_auth(token)
        .json(&PutGrant { grant: serde_json::to_vec(g).unwrap() })
        .send()
        .await
        .unwrap()
        .status()
        .as_u16()
}

async fn grants(s: &common::TestServer, token: &str, vault: &str) -> reqwest::Response {
    client().get(format!("{}/v1/vaults/{vault}/grants", s.base)).bearer_auth(token).send().await.unwrap()
}

fn add(member: &NewAccount, permission: Permission) -> MemberOp {
    MemberOp::AddMember {
        account_id: member.record.account_id.clone(),
        permission,
        sign_key: member.unlocked.public.sign.as_bytes().to_vec(),
        kem_key: member.unlocked.public.kem.as_bytes().to_vec(),
    }
}

#[tokio::test]
async fn lookup_finds_accounts_by_email_or_id_and_omits_unknown_ones() {
    let s = common::start().await;
    let a = owner(&s, "ana@exemplo.com").await;
    let b = owner(&s, "bia@exemplo.com").await;
    let r: AccountLookupResponse = client()
        .post(format!("{}/v1/accounts/lookup", s.base))
        .bearer_auth(&a.session.session_token)
        .json(&AccountLookup {
            emails: vec![" Bia@Exemplo.com ".into(), "ninguem@exemplo.com".into()],
            account_ids: vec![],
        })
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(r.accounts.len(), 1, "o e-mail sem conta não aparece");
    assert_eq!(r.accounts[0].account_id, b.new.record.account_id);
    assert_eq!(r.accounts[0].public_keys, b.new.record.public_keys);

    // Sem sessão, nada.
    let anon =
        client().post(format!("{}/v1/accounts/lookup", s.base)).json(&AccountLookup::default()).send().await.unwrap();
    assert_eq!(anon.status(), 401);
}

#[tokio::test]
async fn removing_a_member_revokes_access_and_closes_the_epoch() {
    let s = common::start().await;
    let mut a = owner(&s, "ana@exemplo.com").await;
    let b = owner(&s, "bia@exemplo.com").await;
    let c = owner(&s, "caio@exemplo.com").await;
    let vault = a.vault();
    let token_b = b.session.session_token.clone();

    // Entrega para quem ainda não é membro é recusada.
    assert_eq!(put_grant(&s, &a.session.session_token, &vault, &a.grant(&b.new, 0)).await, 400);
    assert_eq!(a.post(&s, a.entry(add(&b.new, Permission::Write), 0)).await, 201);
    assert_eq!(a.post(&s, a.entry(add(&c.new, Permission::Read), 0)).await, 201);
    assert_eq!(put_grant(&s, &a.session.session_token, &vault, &a.grant(&b.new, 0)).await, 204);
    let list: GrantList = grants(&s, &token_b, &vault).await.json().await.unwrap();
    assert_eq!(list.grants.len(), 1);

    // Um item entra; uma remoção que não viu esse item fica do lado errado dele.
    assert_eq!(a.push_item(&s, 0).await.status(), 201);
    let stale = a.entry(MemberOp::RemoveMember { account_id: b.new.record.account_id.clone() }, 0);
    assert_eq!(a.post(&s, stale).await, 409);

    let remove = a.entry(MemberOp::RemoveMember { account_id: b.new.record.account_id.clone() }, 1);
    assert_eq!(a.post(&s, remove).await, 201);
    // A Bia não vê mais o cofre nem as entregas antigas.
    assert_eq!(grants(&s, &token_b, &vault).await.status(), 404);
    let left: u64 = s
        .pool
        .get()
        .await
        .unwrap()
        .query_one(
            "SELECT count(*) FROM vault_grants WHERE vault_id = $1 AND recipient = $2",
            &[&vault, &b.new.record.account_id],
        )
        .await
        .unwrap()
        .get::<_, i64>(0) as u64;
    assert_eq!(left, 0);

    // A época 0 se encerra com a rotação; escrever nela passa a ser recusado.
    let rotate = a.entry(MemberOp::RotateEpoch { epoch: 1, chain: vec![1] }, 1);
    assert_eq!(a.post(&s, rotate).await, 201);
    let r = a.push_item(&s, 0).await;
    assert_eq!(r.status(), 409);
    let conflict: EpochConflict = r.json().await.unwrap();
    assert_eq!((conflict.error.as_str(), conflict.epoch), ("epoch_conflict", 1));
    assert_eq!(a.push_item(&s, 1).await.status(), 201);

    // Entrega só na época vigente, e nunca para o ex-membro.
    assert_eq!(put_grant(&s, &a.session.session_token, &vault, &a.grant(&c.new, 0)).await, 400);
    assert_eq!(put_grant(&s, &a.session.session_token, &vault, &a.grant(&c.new, 1)).await, 204);
    assert_eq!(put_grant(&s, &a.session.session_token, &vault, &a.grant(&b.new, 1)).await, 400);

    // Rotação fora de ordem é recusada.
    let skip = a.entry(MemberOp::RotateEpoch { epoch: 5, chain: vec![1] }, 2);
    assert_eq!(a.post(&s, skip).await, 400);
}

#[tokio::test]
async fn orphan_promotion_is_refused_while_a_manager_exists() {
    let s = common::start().await;
    let mut a = owner(&s, "ana@exemplo.com").await;
    let b = owner(&s, "bia@exemplo.com").await;
    assert_eq!(a.post(&s, a.entry(add(&b.new, Permission::Write), 0)).await, 201);
    let promote = MemberEntry::sign(
        &b.new.unlocked.private.sign,
        &a.vault(),
        a.last.seq + 1,
        a.last.hash(),
        &b.new.record.account_id,
        1,
        0,
        MemberOp::PromoteOnOrphan { departed: vec![a.new.record.account_id.clone()] },
    )
    .unwrap();
    assert_eq!(post_member(&s, &b.session.session_token, &a.vault(), &promote).await, 403);

    // Apagada a Ana, o cofre continua com a Bia, que consegue se promover.
    let (solo, shared) = omapasswd_server::admin::delete_account(&s.pool, &a.new.record.account_id).await.unwrap();
    assert_eq!((solo, shared), (0, 1));
    assert_eq!(post_member(&s, &b.session.session_token, &a.vault(), &promote).await, 201);
}
