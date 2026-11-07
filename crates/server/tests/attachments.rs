//! Anexos: limite de corpo só nesta rota, e isolamento entre contas.

mod common;

use common::{client, register};

fn url(s: &common::TestServer, vault: &str, att: &str) -> String {
    format!("{}/v1/vaults/{vault}/attachments/{att}", s.base)
}

#[tokio::test]
async fn upload_limit_is_about_50_mb() {
    let s = common::start().await;
    let (session, new) = register(&s, "eu@exemplo.com").await;
    let vault = &new.personal_vault.vault_id;

    let ok = vec![7u8; 49 * 1024 * 1024];
    let r = client()
        .put(url(&s, vault, &"a".repeat(32)))
        .bearer_auth(&session.session_token)
        .body(ok.clone())
        .send()
        .await
        .unwrap();
    assert_eq!(r.status(), 201);
    let back = client()
        .get(url(&s, vault, &"a".repeat(32)))
        .bearer_auth(&session.session_token)
        .send()
        .await
        .unwrap();
    assert_eq!(back.bytes().await.unwrap().len(), ok.len());

    let too_big = vec![7u8; 51 * 1024 * 1024];
    let r = client()
        .put(url(&s, vault, &"b".repeat(32)))
        .bearer_auth(&session.session_token)
        .body(too_big)
        .send()
        .await
        .unwrap();
    assert_eq!(r.status(), 413);
}

#[tokio::test]
async fn other_routes_keep_the_default_limit() {
    let s = common::start().await;
    // 3 MB de JSON no login: acima do padrão de 2 MB.
    let big = format!("{{\"email\":\"{}\"}}", "a".repeat(3 * 1024 * 1024));
    let r = client()
        .post(format!("{}/v1/prelogin", s.base))
        .header("content-type", "application/json")
        .body(big)
        .send()
        .await
        .unwrap();
    assert_eq!(r.status(), 413);
}

#[tokio::test]
async fn attachments_of_another_account_do_not_exist() {
    let s = common::start().await;
    let (a, a_new) = register(&s, "a@exemplo.com").await;
    let (b, _) = register(&s, "b@exemplo.com").await;
    let vault = &a_new.personal_vault.vault_id;
    let att = "c".repeat(32);
    client()
        .put(url(&s, vault, &att))
        .bearer_auth(&a.session_token)
        .body(vec![1, 2, 3])
        .send()
        .await
        .unwrap();
    for status in [
        client()
            .get(url(&s, vault, &att))
            .bearer_auth(&b.session_token)
            .send()
            .await
            .unwrap()
            .status(),
        client()
            .put(url(&s, vault, &"d".repeat(32)))
            .bearer_auth(&b.session_token)
            .body(vec![1])
            .send()
            .await
            .unwrap()
            .status(),
        client()
            .delete(url(&s, vault, &att))
            .bearer_auth(&b.session_token)
            .send()
            .await
            .unwrap()
            .status(),
    ] {
        assert_eq!(status, 404);
    }
    // O anexo da conta A continua lá.
    let r = client()
        .get(url(&s, vault, &att))
        .bearer_auth(&a.session_token)
        .send()
        .await
        .unwrap();
    assert_eq!(r.bytes().await.unwrap().as_ref(), &[1, 2, 3]);
}
