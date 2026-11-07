mod common;

use omapasswd_proto::api::InfoResponse;

#[tokio::test]
async fn healthz_and_info() {
    let s = common::start().await;
    let r = reqwest::get(format!("{}/healthz", s.base)).await.unwrap();
    assert_eq!(r.status(), 200);
    assert_eq!(r.text().await.unwrap(), "ok");

    let info: InfoResponse = reqwest::get(format!("{}/v1/info", s.base))
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(info.protocols, vec![1]);
    assert_eq!(info.min_client_version, "0.1.0");
}

#[tokio::test]
async fn migrations_are_idempotent() {
    let s = common::start().await;
    // Rodar de novo não reaplica nem falha.
    let v = omapasswd_server::db::migrate(&s.pool).await.unwrap();
    assert_eq!(v, 4);
    let client = s.pool.get().await.unwrap();
    let n: i64 = client
        .query_one("SELECT count(*) FROM schema_migrations", &[])
        .await
        .unwrap()
        .get(0);
    assert_eq!(n, 4);
}
