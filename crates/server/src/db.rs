//! Conexão com o PostgreSQL e migrações embutidas.
//!
//! As migrações são arquivos SQL compilados no binário e aplicados em ordem,
//! cada uma numa transação, com a versão registrada em `schema_migrations`.
//! Elas só andam para frente; o rollback do servidor é o `pg_dump` diário.

use deadpool_postgres::{Manager, ManagerConfig, Pool, RecyclingMethod};
use tokio_postgres::NoTls;

/// Migrações em ordem. Nunca altere uma já publicada: acrescente outra.
pub const MIGRATIONS: &[(i32, &str)] = &[
    (1, include_str!("../migrations/0001_init.sql")),
    (2, include_str!("../migrations/0002_server_meta.sql")),
    (3, include_str!("../migrations/0003_pairing_fetch.sql")),
    (4, include_str!("../migrations/0004_device_revocations.sql")),
];

#[derive(Debug, thiserror::Error)]
pub enum DbError {
    #[error("banco: {0}")]
    Postgres(#[from] tokio_postgres::Error),
    #[error("pool: {0}")]
    Pool(#[from] deadpool_postgres::PoolError),
    #[error("configuração do banco: {0}")]
    Config(String),
    #[error("banco com esquema {0}, mais novo que este servidor ({1})")]
    TooNew(i32, i32),
}

/// Cria o pool a partir de uma URL `postgres://…`.
pub fn pool(database_url: &str, max_size: usize) -> Result<Pool, DbError> {
    let config: tokio_postgres::Config = database_url
        .parse()
        .map_err(|e: tokio_postgres::Error| DbError::Config(e.to_string()))?;
    let manager = Manager::from_config(
        config,
        NoTls,
        ManagerConfig {
            recycling_method: RecyclingMethod::Fast,
        },
    );
    Pool::builder(manager)
        .max_size(max_size)
        .build()
        .map_err(|e| DbError::Config(e.to_string()))
}

/// Aplica as migrações pendentes. Devolve a versão final.
pub async fn migrate(pool: &Pool) -> Result<i32, DbError> {
    let mut client = pool.get().await?;
    client
        .batch_execute(
            "CREATE TABLE IF NOT EXISTS schema_migrations (
                version    INTEGER PRIMARY KEY,
                applied_at TIMESTAMPTZ NOT NULL DEFAULT now()
            )",
        )
        .await?;
    // Um servidor por vez aplica migrações.
    client.execute("SELECT pg_advisory_lock(7373)", &[]).await?;
    let result = async {
        let current: i32 = client
            .query_one(
                "SELECT COALESCE(MAX(version), 0) FROM schema_migrations",
                &[],
            )
            .await?
            .get(0);
        let latest = MIGRATIONS.last().map(|m| m.0).unwrap_or(0);
        if current > latest {
            return Err(DbError::TooNew(current, latest));
        }
        for (version, sql) in MIGRATIONS.iter().filter(|(v, _)| *v > current) {
            let tx = client.transaction().await?;
            tx.batch_execute(sql).await?;
            tx.execute(
                "INSERT INTO schema_migrations (version) VALUES ($1)",
                &[version],
            )
            .await?;
            tx.commit().await?;
            tracing::info!(version, "migração aplicada");
        }
        Ok(latest)
    }
    .await;
    client
        .execute("SELECT pg_advisory_unlock(7373)", &[])
        .await?;
    result
}
