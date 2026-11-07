//! Comandos de administração.

mod common;

use common::{client, register, register_request};
use omapasswd_server::admin;

fn args(s: &str) -> Vec<String> {
    s.split_whitespace().map(str::to_owned).collect()
}

#[tokio::test]
async fn invite_create_prints_code_and_link_and_works() {
    let s = common::start().await;
    let out = admin::run(
        &s.pool,
        &args("invite create --ttl 7d --note família"),
        Some("https://senhas.exemplo.com/"),
    )
    .await
    .unwrap();
    assert!(out.contains("Válido por: 7 dia(s)"), "{out}");
    let code = out
        .lines()
        .find_map(|l| l.strip_prefix("Convite: "))
        .unwrap()
        .to_owned();
    assert!(out.contains(&format!(
        "omapasswd://join?server=https://senhas.exemplo.com&invite={code}"
    )));
    let (req, _) = register_request(&code, "novo@exemplo.com");
    let r = client()
        .post(format!("{}/v1/accounts", s.base))
        .json(&req)
        .send()
        .await
        .unwrap();
    assert_eq!(r.status(), 200);

    let revoked = admin::run(&s.pool, &args("invite create"), None)
        .await
        .unwrap();
    let code = revoked
        .lines()
        .find_map(|l| l.strip_prefix("Convite: "))
        .unwrap()
        .to_owned();
    admin::run(&s.pool, &args(&format!("invite revoke {code}")), None)
        .await
        .unwrap();
    assert!(
        admin::run(&s.pool, &args(&format!("invite revoke {code}")), None)
            .await
            .is_err()
    );
}

#[tokio::test]
async fn account_list_shows_no_secrets() {
    let s = common::start().await;
    let (_, new) = register(&s, "eu@exemplo.com").await;
    let out = admin::run(&s.pool, &args("account list"), None)
        .await
        .unwrap();
    assert!(
        out.contains("eu@exemplo.com") && out.contains("ativa"),
        "{out}"
    );
    assert!(!out.contains(&new.record.account_id));
}

#[tokio::test]
async fn disable_blocks_sessions_and_enable_restores() {
    let s = common::start().await;
    let (session, _) = register(&s, "eu@exemplo.com").await;
    admin::run(&s.pool, &args("account disable eu@exemplo.com"), None)
        .await
        .unwrap();
    let r = client()
        .get(format!("{}/v1/account", s.base))
        .bearer_auth(&session.session_token)
        .send()
        .await
        .unwrap();
    assert_eq!(r.status(), 401);
    admin::run(&s.pool, &args("account enable EU@exemplo.com"), None)
        .await
        .unwrap();
    assert!(
        admin::run(&s.pool, &args("account disable ninguem@exemplo.com"), None)
            .await
            .is_err()
    );
}

#[tokio::test]
async fn delete_keeps_shared_vaults_for_the_other_members() {
    let s = common::start().await;
    let (_, a) = register(&s, "a@exemplo.com").await;
    let (_, b) = register(&s, "b@exemplo.com").await;
    // A compartilhou o cofre Pessoal dela com B (o fluxo completo vem no grupo 10).
    let db = s.pool.get().await.unwrap();
    db.execute(
        "INSERT INTO vault_members (vault_id, account_id, permission) VALUES ($1, $2, 'write')",
        &[&a.personal_vault.vault_id, &b.record.account_id],
    )
    .await
    .unwrap();
    // Um cofre só de A, além do Pessoal.
    db.execute(
        "INSERT INTO vaults (vault_id, created_by) VALUES ('solo', $1)",
        &[&a.record.account_id],
    )
    .await
    .unwrap();
    db.execute("INSERT INTO vault_members (vault_id, account_id, permission) VALUES ('solo', $1, 'manage')", &[&a.record.account_id])
        .await
        .unwrap();

    assert!(
        admin::run(&s.pool, &args("account delete a@exemplo.com"), None)
            .await
            .is_err(),
        "exige --yes"
    );
    let out = admin::run(&s.pool, &args("account delete a@exemplo.com --yes"), None)
        .await
        .unwrap();
    assert!(out.contains("Cofres removidos: 1"), "{out}");

    let exists = |id: String| {
        let pool = s.pool.clone();
        async move {
            let c = pool.get().await.unwrap();
            c.query_opt("SELECT 1 FROM vaults WHERE vault_id = $1", &[&id])
                .await
                .unwrap()
                .is_some()
        }
    };
    assert!(!exists("solo".into()).await, "cofre só de A removido");
    assert!(
        exists(a.personal_vault.vault_id.clone()).await,
        "cofre compartilhado continua com B"
    );
    let members: i64 = db
        .query_one(
            "SELECT count(*) FROM vault_members WHERE vault_id = $1",
            &[&a.personal_vault.vault_id],
        )
        .await
        .unwrap()
        .get(0);
    assert_eq!(members, 1);
    assert!(exists(b.personal_vault.vault_id.clone()).await);
}
