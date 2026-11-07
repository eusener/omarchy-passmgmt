//! Logs de cofre no servidor: push, pull, escrita concorrente e isolamento.

mod common;

use common::{client, register};
use omapasswd_core::crypto::account::NewAccount;
use omapasswd_core::vault::itemlog::{ItemChange, ItemEntry};
use omapasswd_core::vault::members::{MemberEntry, MemberOp, Permission};
use omapasswd_proto::api::{
    AppendMemberEntry, HeadConflict, ItemRecord, ItemRecords, MemberEntries, SessionResponse,
    VaultSummary,
};

fn change(new: &NewAccount, vault: &str, item: &str, envelope: &[u8]) -> ItemChange {
    ItemChange {
        vault_id: vault.into(),
        item_id: item.into(),
        rev: 1,
        epoch: 0,
        author: new.record.account_id.clone(),
        timestamp: 1,
        deleted: false,
        conflict: false,
        envelope: envelope.to_vec(),
    }
}

async fn push(
    s: &common::TestServer,
    token: &str,
    vault: &str,
    entry: &ItemEntry,
    envelope: &[u8],
) -> reqwest::Response {
    client()
        .post(format!("{}/v1/vaults/{vault}/items", s.base))
        .bearer_auth(token)
        .json(&ItemRecord {
            entry: serde_json::to_vec(entry).unwrap(),
            envelope: envelope.to_vec(),
        })
        .send()
        .await
        .unwrap()
}

#[tokio::test]
async fn push_pull_and_concurrent_writes_end_up_in_sequence() {
    let s = common::start().await;
    let (session, new) = register(&s, "eu@exemplo.com").await;
    let vault = new.personal_vault.vault_id.clone();
    let key = &new.unlocked.private.sign;

    // Desktop e notebook escrevem itens diferentes a partir da mesma cabeça.
    let desktop =
        ItemEntry::sign(key, &change(&new, &vault, "a", b"cifrado-a"), 1, [0; 32]).unwrap();
    let laptop =
        ItemEntry::sign(key, &change(&new, &vault, "b", b"cifrado-b"), 1, [0; 32]).unwrap();
    assert_eq!(
        push(&s, &session.session_token, &vault, &desktop, b"cifrado-a")
            .await
            .status(),
        201
    );
    let r = push(&s, &session.session_token, &vault, &laptop, b"cifrado-b").await;
    assert_eq!(r.status(), 409);
    let conflict: HeadConflict = r.json().await.unwrap();
    let head = conflict.head.unwrap();
    assert_eq!(head.seq, 1);
    assert_eq!(head.hash, desktop.hash().to_vec());

    // O notebook refaz sobre a nova cabeça, reassina e envia.
    let retried = ItemEntry::sign(
        key,
        &change(&new, &vault, "b", b"cifrado-b"),
        head.seq + 1,
        desktop.hash(),
    )
    .unwrap();
    assert_eq!(
        push(&s, &session.session_token, &vault, &retried, b"cifrado-b")
            .await
            .status(),
        201
    );

    let records: ItemRecords = client()
        .get(format!("{}/v1/vaults/{vault}/items?since=0", s.base))
        .bearer_auth(&session.session_token)
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    let entries: Vec<ItemEntry> = records
        .records
        .iter()
        .map(|r| serde_json::from_slice(&r.entry).unwrap())
        .collect();
    assert_eq!(
        entries
            .iter()
            .map(|e| e.item_id.as_str())
            .collect::<Vec<_>>(),
        ["a", "b"]
    );
    assert_eq!(entries[1].prev_hash, entries[0].hash());
    // Pull incremental: só o que veio depois.
    let later: ItemRecords = client()
        .get(format!("{}/v1/vaults/{vault}/items?since=1", s.base))
        .bearer_auth(&session.session_token)
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(later.records.len(), 1);

    let list: Vec<VaultSummary> = client()
        .get(format!("{}/v1/vaults", s.base))
        .bearer_auth(&session.session_token)
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(list.len(), 1);
    assert_eq!(list[0].items.as_ref().unwrap().seq, 2);
    assert_eq!(list[0].members.seq, 0);
}

#[tokio::test]
async fn envelope_must_match_the_signed_hash() {
    let s = common::start().await;
    let (session, new) = register(&s, "eu@exemplo.com").await;
    let vault = new.personal_vault.vault_id.clone();
    let e = ItemEntry::sign(
        &new.unlocked.private.sign,
        &change(&new, &vault, "a", b"original"),
        1,
        [0; 32],
    )
    .unwrap();
    assert_eq!(
        push(&s, &session.session_token, &vault, &e, b"trocado")
            .await
            .status(),
        400
    );
}

#[tokio::test]
async fn another_account_cannot_read_alter_or_delete_a_vault() {
    let s = common::start().await;
    let (a, a_new) = register(&s, "a@exemplo.com").await;
    let (b, b_new) = register(&s, "b@exemplo.com").await;
    let vault = a_new.personal_vault.vault_id.clone();
    let c = client();
    let base = &s.base;
    let tb = &b.session_token;

    let statuses = [
        c.get(format!("{base}/v1/vaults/{vault}/members"))
            .bearer_auth(tb)
            .send()
            .await
            .unwrap()
            .status(),
        c.get(format!("{base}/v1/vaults/{vault}/items"))
            .bearer_auth(tb)
            .send()
            .await
            .unwrap()
            .status(),
        c.get(format!("{base}/v1/vaults/{vault}/grants"))
            .bearer_auth(tb)
            .send()
            .await
            .unwrap()
            .status(),
        push(
            &s,
            tb,
            &vault,
            &ItemEntry::sign(
                &b_new.unlocked.private.sign,
                &change(&b_new, &vault, "x", b"x"),
                1,
                [0; 32],
            )
            .unwrap(),
            b"x",
        )
        .await
        .status(),
        c.delete(format!("{base}/v1/vaults/{vault}"))
            .bearer_auth(tb)
            .send()
            .await
            .unwrap()
            .status(),
    ];
    for st in statuses {
        assert_eq!(st, 404, "cofre alheio responde como inexistente");
    }
    // B só vê o próprio cofre; o de A continua inteiro.
    let list: Vec<VaultSummary> = c
        .get(format!("{base}/v1/vaults"))
        .bearer_auth(tb)
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(list.len(), 1);
    assert_eq!(list[0].vault_id, b_new.personal_vault.vault_id);
    let entries: MemberEntries = c
        .get(format!("{base}/v1/vaults/{vault}/members"))
        .bearer_auth(&a.session_token)
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(entries.entries.len(), 1);
}

async fn add_member(
    s: &common::TestServer,
    owner: &SessionResponse,
    owner_new: &NewAccount,
    member: &NewAccount,
    permission: Permission,
) -> u16 {
    let vault = &owner_new.personal_vault.vault_id;
    let genesis = &owner_new.personal_vault.genesis;
    let entry = MemberEntry::sign(
        &owner_new.unlocked.private.sign,
        vault,
        1,
        genesis.hash(),
        &owner_new.record.account_id,
        2,
        0,
        MemberOp::AddMember {
            account_id: member.record.account_id.clone(),
            permission,
            sign_key: member.unlocked.public.sign.as_bytes().to_vec(),
            kem_key: member.unlocked.public.kem.as_bytes().to_vec(),
        },
    )
    .unwrap();
    client()
        .post(format!("{}/v1/vaults/{vault}/members", s.base))
        .bearer_auth(&owner.session_token)
        .json(&AppendMemberEntry {
            entry: serde_json::to_vec(&entry).unwrap(),
        })
        .send()
        .await
        .unwrap()
        .status()
        .as_u16()
}

#[tokio::test]
async fn read_only_member_cannot_write() {
    let s = common::start().await;
    let (a, a_new) = register(&s, "a@exemplo.com").await;
    let (b, b_new) = register(&s, "b@exemplo.com").await;
    assert_eq!(
        add_member(&s, &a, &a_new, &b_new, Permission::Read).await,
        201
    );
    let vault = &a_new.personal_vault.vault_id;
    // B lê, mas não escreve.
    let r = client()
        .get(format!("{}/v1/vaults/{vault}/items", s.base))
        .bearer_auth(&b.session_token)
        .send()
        .await
        .unwrap();
    assert_eq!(r.status(), 200);
    let e = ItemEntry::sign(
        &b_new.unlocked.private.sign,
        &change(&b_new, vault, "x", b"x"),
        1,
        [0; 32],
    )
    .unwrap();
    assert_eq!(
        push(&s, &b.session_token, vault, &e, b"x").await.status(),
        403
    );
    // E não mexe no log de membros.
    assert_eq!(
        add_member(&s, &b, &a_new, &b_new, Permission::Manage).await,
        400,
        "autor diferente da sessão"
    );
}
