//! Cache local em SQLite. Guarda apenas o que o servidor também veria: texto
//! cifrado, identificadores, números de revisão e registros assinados. Um
//! arquivo de cache copiado não revela conteúdo sem a chave de conta.
//!
//! O esquema evolui por migrações numeradas, aplicadas em ordem e registradas
//! em `PRAGMA user_version`.

use std::path::Path;

use rusqlite::{Connection, OptionalExtension, params};

/// Erros do cache local.
#[derive(Debug, thiserror::Error)]
pub enum CacheError {
    #[error("banco local: {0}")]
    Sql(#[from] rusqlite::Error),
    #[error("cache criado por uma versão mais nova do omapasswd (esquema {0})")]
    TooNew(u32),
    #[error("não encontrado")]
    NotFound,
}

pub type Result<T> = std::result::Result<T, CacheError>;

/// Migrações do esquema: `MIGRATIONS[i]` leva a versão `i` para `i + 1`.
const MIGRATIONS: &[&str] = &[
    // 1: esquema inicial.
    r#"
    CREATE TABLE meta (
        key   TEXT PRIMARY KEY,
        value BLOB NOT NULL
    );
    CREATE TABLE vaults (
        vault_id      TEXT PRIMARY KEY,
        name_envelope BLOB,
        epoch         INTEGER NOT NULL DEFAULT 0,
        wrapped_key   BLOB,
        frozen        INTEGER NOT NULL DEFAULT 0
    );
    CREATE TABLE items (
        vault_id   TEXT NOT NULL,
        item_id    TEXT NOT NULL,
        rev        INTEGER NOT NULL,
        epoch      INTEGER NOT NULL,
        envelope   BLOB NOT NULL,
        deleted_at INTEGER,
        pending    INTEGER NOT NULL DEFAULT 0,
        PRIMARY KEY (vault_id, item_id)
    );
    CREATE TABLE item_revisions (
        vault_id   TEXT NOT NULL,
        item_id    TEXT NOT NULL,
        rev        INTEGER NOT NULL,
        epoch      INTEGER NOT NULL,
        envelope   BLOB NOT NULL,
        created_at INTEGER NOT NULL,
        conflict   INTEGER NOT NULL DEFAULT 0,
        PRIMARY KEY (vault_id, item_id, rev)
    );
    CREATE TABLE item_bases (
        vault_id TEXT NOT NULL,
        item_id  TEXT NOT NULL,
        rev      INTEGER NOT NULL,
        epoch    INTEGER NOT NULL,
        envelope BLOB NOT NULL,
        PRIMARY KEY (vault_id, item_id)
    );
    CREATE TABLE attachments (
        attachment_id TEXT PRIMARY KEY,
        vault_id      TEXT NOT NULL,
        envelope      BLOB NOT NULL
    );
    CREATE TABLE logs (
        vault_id TEXT NOT NULL,
        log      TEXT NOT NULL,
        seq      INTEGER NOT NULL,
        entry    BLOB NOT NULL,
        PRIMARY KEY (vault_id, log, seq)
    );
    CREATE TABLE cursors (
        vault_id TEXT NOT NULL,
        log      TEXT NOT NULL,
        seq      INTEGER NOT NULL,
        hash     BLOB NOT NULL,
        PRIMARY KEY (vault_id, log)
    );
    CREATE TABLE server_heads (
        vault_id    TEXT NOT NULL,
        log         TEXT NOT NULL,
        seq         INTEGER NOT NULL,
        signed      BLOB NOT NULL,
        received_at INTEGER NOT NULL,
        PRIMARY KEY (vault_id, log, seq)
    );
    CREATE TABLE outbox (
        id         INTEGER PRIMARY KEY AUTOINCREMENT,
        vault_id   TEXT NOT NULL,
        item_id    TEXT NOT NULL,
        base_rev   INTEGER,
        epoch      INTEGER NOT NULL,
        envelope   BLOB NOT NULL,
        deleted    INTEGER NOT NULL DEFAULT 0,
        created_at INTEGER NOT NULL
    );
    "#,
    // 2: cache das faixas de senhas vazadas (cifradas, por HMAC do prefixo).
    r#"
    CREATE TABLE breach_ranges (
        tag        BLOB PRIMARY KEY,
        fetched_at INTEGER NOT NULL,
        envelope   BLOB NOT NULL
    );
    "#,
    // 3: anexos no servidor. `uploaded` marca o que já subiu; `attachment_wants`
    // guarda os anexos citados por itens recebidos e ainda não baixados.
    r#"
    ALTER TABLE attachments ADD COLUMN uploaded INTEGER NOT NULL DEFAULT 0;
    CREATE TABLE attachment_wants (
        vault_id      TEXT NOT NULL,
        attachment_id TEXT NOT NULL,
        PRIMARY KEY (vault_id, attachment_id)
    );
    "#,
];

/// Uma linha de item cifrado.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoredItem {
    pub vault_id: String,
    pub item_id: String,
    pub rev: u64,
    pub epoch: u32,
    pub envelope: Vec<u8>,
    pub deleted_at: Option<i64>,
    pub pending: bool,
}

/// Uma revisão anterior de um item.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoredRevision {
    pub rev: u64,
    pub epoch: u32,
    pub envelope: Vec<u8>,
    pub created_at: i64,
    pub conflict: bool,
}

/// Uma alteração local ainda não enviada ao servidor.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OutboxEntry {
    pub id: i64,
    pub vault_id: String,
    pub item_id: String,
    pub base_rev: Option<u64>,
    pub epoch: u32,
    pub envelope: Vec<u8>,
    pub deleted: bool,
    pub created_at: i64,
}

/// Cofre conhecido localmente.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoredVault {
    pub vault_id: String,
    pub name_envelope: Option<Vec<u8>>,
    pub epoch: u32,
    pub wrapped_key: Option<Vec<u8>>,
    pub frozen: bool,
}

/// Cursor de verificação de um log: última posição e hash verificados.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Cursor {
    pub seq: u64,
    pub hash: Vec<u8>,
}

/// O cache local de uma conta.
pub struct Cache {
    conn: Connection,
}

impl Cache {
    /// Abre (ou cria) o cache em `path` e aplica as migrações pendentes.
    pub fn open(path: &Path) -> Result<Self> {
        Self::init(Connection::open(path)?)
    }

    /// Cache em memória, para testes.
    pub fn in_memory() -> Result<Self> {
        Self::init(Connection::open_in_memory()?)
    }

    fn init(conn: Connection) -> Result<Self> {
        conn.pragma_update(None, "journal_mode", "WAL")?;
        conn.pragma_update(None, "foreign_keys", "ON")?;
        conn.pragma_update(None, "secure_delete", "ON")?;
        let mut cache = Self { conn };
        cache.migrate(MIGRATIONS)?;
        Ok(cache)
    }

    fn migrate(&mut self, migrations: &[&str]) -> Result<()> {
        let version: u32 = self.conn.pragma_query_value(None, "user_version", |r| r.get(0))?;
        if version as usize > migrations.len() {
            return Err(CacheError::TooNew(version));
        }
        for (i, sql) in migrations.iter().enumerate().skip(version as usize) {
            let tx = self.conn.transaction()?;
            tx.execute_batch(sql)?;
            tx.pragma_update(None, "user_version", (i + 1) as u32)?;
            tx.commit()?;
        }
        Ok(())
    }

    pub fn schema_version(&self) -> Result<u32> {
        Ok(self.conn.pragma_query_value(None, "user_version", |r| r.get(0))?)
    }

    // ---- meta ----

    pub fn set_meta(&self, key: &str, value: &[u8]) -> Result<()> {
        self.conn.execute(
            "INSERT INTO meta (key, value) VALUES (?1, ?2) ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            params![key, value],
        )?;
        Ok(())
    }

    pub fn meta(&self, key: &str) -> Result<Option<Vec<u8>>> {
        Ok(self.conn.query_row("SELECT value FROM meta WHERE key = ?1", [key], |r| r.get(0)).optional()?)
    }

    // ---- faixas de senhas vazadas ----

    pub fn breach_range(&self, tag: &[u8]) -> Result<Option<(i64, Vec<u8>)>> {
        Ok(self
            .conn
            .query_row("SELECT fetched_at, envelope FROM breach_ranges WHERE tag = ?1", [tag], |r| {
                Ok((r.get(0)?, r.get(1)?))
            })
            .optional()?)
    }

    pub fn put_breach_range(&self, tag: &[u8], fetched_at: i64, envelope: &[u8]) -> Result<()> {
        self.conn.execute(
            "INSERT INTO breach_ranges (tag, fetched_at, envelope) VALUES (?1, ?2, ?3) \
             ON CONFLICT(tag) DO UPDATE SET fetched_at = excluded.fetched_at, envelope = excluded.envelope",
            params![tag, fetched_at, envelope],
        )?;
        Ok(())
    }

    /// Todas as linhas do cache de vazamentos, como estão no disco (testes e
    /// conferência de que nada fica em claro).
    pub fn dump_breach_rows(&self) -> Result<Vec<(Vec<u8>, Vec<u8>)>> {
        let mut st = self.conn.prepare("SELECT tag, envelope FROM breach_ranges")?;
        let rows = st.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(rows)
    }

    // ---- cofres ----

    pub fn put_vault(&self, v: &StoredVault) -> Result<()> {
        self.conn.execute(
            "INSERT INTO vaults (vault_id, name_envelope, epoch, wrapped_key, frozen) VALUES (?1, ?2, ?3, ?4, ?5)
             ON CONFLICT(vault_id) DO UPDATE SET name_envelope = excluded.name_envelope, epoch = excluded.epoch,
             wrapped_key = excluded.wrapped_key, frozen = excluded.frozen",
            params![v.vault_id, v.name_envelope, v.epoch, v.wrapped_key, v.frozen],
        )?;
        Ok(())
    }

    pub fn vault(&self, vault_id: &str) -> Result<StoredVault> {
        self.conn
            .query_row(
                "SELECT vault_id, name_envelope, epoch, wrapped_key, frozen FROM vaults WHERE vault_id = ?1",
                [vault_id],
                row_to_vault,
            )
            .optional()?
            .ok_or(CacheError::NotFound)
    }

    pub fn vaults(&self) -> Result<Vec<StoredVault>> {
        let mut stmt = self
            .conn
            .prepare("SELECT vault_id, name_envelope, epoch, wrapped_key, frozen FROM vaults ORDER BY vault_id")?;
        let rows = stmt.query_map([], row_to_vault)?;
        Ok(rows.collect::<std::result::Result<_, _>>()?)
    }

    pub fn delete_vault(&self, vault_id: &str) -> Result<()> {
        for table in [
            "items",
            "item_revisions",
            "item_bases",
            "attachments",
            "attachment_wants",
            "logs",
            "cursors",
            "server_heads",
            "outbox",
        ] {
            self.conn.execute(&format!("DELETE FROM {table} WHERE vault_id = ?1"), [vault_id])?;
        }
        self.conn.execute("DELETE FROM vaults WHERE vault_id = ?1", [vault_id])?;
        Ok(())
    }

    // ---- itens ----

    /// Grava a versão atual de um item. Se já havia uma versão, ela vai para
    /// o histórico de revisões, na mesma transação.
    pub fn put_item(&mut self, item: &StoredItem, now: i64, conflict: bool) -> Result<()> {
        let tx = self.conn.transaction()?;
        let previous: Option<(u64, u32, Vec<u8>)> = tx
            .query_row(
                "SELECT rev, epoch, envelope FROM items WHERE vault_id = ?1 AND item_id = ?2",
                params![item.vault_id, item.item_id],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .optional()?;
        if let Some((rev, epoch, envelope)) = previous
            && envelope != item.envelope
        {
            // A edição local e a versão remota que a substitui no merge podem
            // ter o mesmo `rev`: a perdedora de um conflito, arquivada primeiro,
            // não é sobrescrita pela outra.
            tx.execute(
                "INSERT INTO item_revisions (vault_id, item_id, rev, epoch, envelope, created_at, conflict)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)
                 ON CONFLICT(vault_id, item_id, rev) DO UPDATE SET epoch = excluded.epoch,
                 envelope = excluded.envelope, created_at = excluded.created_at, conflict = excluded.conflict
                 WHERE item_revisions.conflict = 0 OR excluded.conflict = 1",
                params![item.vault_id, item.item_id, rev, epoch, envelope, now, conflict],
            )?;
        }
        tx.execute(
            "INSERT INTO items (vault_id, item_id, rev, epoch, envelope, deleted_at, pending) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)
             ON CONFLICT(vault_id, item_id) DO UPDATE SET rev = excluded.rev, epoch = excluded.epoch,
             envelope = excluded.envelope, deleted_at = excluded.deleted_at, pending = excluded.pending",
            params![item.vault_id, item.item_id, item.rev, item.epoch, item.envelope, item.deleted_at, item.pending],
        )?;
        tx.commit()?;
        Ok(())
    }

    pub fn item(&self, vault_id: &str, item_id: &str) -> Result<StoredItem> {
        self.conn
            .query_row(
                "SELECT vault_id, item_id, rev, epoch, envelope, deleted_at, pending FROM items
                 WHERE vault_id = ?1 AND item_id = ?2",
                params![vault_id, item_id],
                row_to_item,
            )
            .optional()?
            .ok_or(CacheError::NotFound)
    }

    /// Itens de um cofre, incluindo os da lixeira (`deleted_at` preenchido).
    pub fn items(&self, vault_id: &str) -> Result<Vec<StoredItem>> {
        let mut stmt = self.conn.prepare(
            "SELECT vault_id, item_id, rev, epoch, envelope, deleted_at, pending FROM items
             WHERE vault_id = ?1 ORDER BY item_id",
        )?;
        let rows = stmt.query_map([vault_id], row_to_item)?;
        Ok(rows.collect::<std::result::Result<_, _>>()?)
    }

    pub fn revisions(&self, vault_id: &str, item_id: &str) -> Result<Vec<StoredRevision>> {
        let mut stmt = self.conn.prepare(
            "SELECT rev, epoch, envelope, created_at, conflict FROM item_revisions
             WHERE vault_id = ?1 AND item_id = ?2 ORDER BY rev DESC, created_at DESC",
        )?;
        let rows = stmt.query_map(params![vault_id, item_id], |r| {
            Ok(StoredRevision {
                rev: r.get(0)?,
                epoch: r.get(1)?,
                envelope: r.get(2)?,
                created_at: r.get(3)?,
                conflict: r.get(4)?,
            })
        })?;
        Ok(rows.collect::<std::result::Result<_, _>>()?)
    }

    /// Marca como apagados os itens que ainda não estão e não têm alteração na
    /// fila, e grava em `meta` até onde o log foi conferido, tudo ou nada.
    pub fn apply_deletes(
        &mut self,
        vault_id: &str,
        deletes: &[(String, i64)],
        meta_key: &str,
        meta: &[u8],
    ) -> Result<usize> {
        let tx = self.conn.transaction()?;
        let mut applied = 0;
        for (item_id, deleted_at) in deletes {
            applied += tx.execute(
                "UPDATE items SET deleted_at = ?3 WHERE vault_id = ?1 AND item_id = ?2 AND deleted_at IS NULL
                 AND NOT EXISTS (SELECT 1 FROM outbox WHERE vault_id = ?1 AND item_id = ?2)",
                params![vault_id, item_id, deleted_at],
            )?;
        }
        tx.execute(
            "INSERT INTO meta (key, value) VALUES (?1, ?2) ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            params![meta_key, meta],
        )?;
        tx.commit()?;
        Ok(applied)
    }

    /// Remove definitivamente um item e todo o seu histórico.
    pub fn purge_item(&mut self, vault_id: &str, item_id: &str) -> Result<()> {
        let tx = self.conn.transaction()?;
        for table in ["items", "item_revisions", "item_bases"] {
            tx.execute(
                &format!("DELETE FROM {table} WHERE vault_id = ?1 AND item_id = ?2"),
                params![vault_id, item_id],
            )?;
        }
        tx.commit()?;
        Ok(())
    }

    /// Mantém as `keep` revisões mais recentes de cada item, mas nunca apaga
    /// revisões de conflito mais novas que `conflict_cutoff`.
    pub fn prune_revisions(&self, keep: u32, conflict_cutoff: i64) -> Result<usize> {
        Ok(self.conn.execute(
            "DELETE FROM item_revisions WHERE rowid IN (
                SELECT rowid FROM (
                    SELECT rowid, conflict, created_at,
                           ROW_NUMBER() OVER (PARTITION BY vault_id, item_id ORDER BY rev DESC, created_at DESC) AS n
                    FROM item_revisions
                ) WHERE n > ?1 AND NOT (conflict = 1 AND created_at >= ?2)
            )",
            params![keep, conflict_cutoff],
        )?)
    }

    /// Base do merge em três vias: a última versão do item confirmada pelo servidor.
    pub fn set_base(&self, vault_id: &str, item_id: &str, rev: u64, epoch: u32, envelope: &[u8]) -> Result<()> {
        self.conn.execute(
            "INSERT OR REPLACE INTO item_bases (vault_id, item_id, rev, epoch, envelope) VALUES (?1, ?2, ?3, ?4, ?5)",
            params![vault_id, item_id, rev, epoch, envelope],
        )?;
        Ok(())
    }

    pub fn base(&self, vault_id: &str, item_id: &str) -> Result<Option<(u64, u32, Vec<u8>)>> {
        Ok(self
            .conn
            .query_row(
                "SELECT rev, epoch, envelope FROM item_bases WHERE vault_id = ?1 AND item_id = ?2",
                params![vault_id, item_id],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .optional()?)
    }

    // ---- anexos ----

    pub fn put_attachment(&self, attachment_id: &str, vault_id: &str, envelope: &[u8]) -> Result<()> {
        self.conn.execute(
            "INSERT OR REPLACE INTO attachments (attachment_id, vault_id, envelope) VALUES (?1, ?2, ?3)",
            params![attachment_id, vault_id, envelope],
        )?;
        Ok(())
    }

    pub fn attachment(&self, attachment_id: &str) -> Result<(String, Vec<u8>)> {
        self.conn
            .query_row("SELECT vault_id, envelope FROM attachments WHERE attachment_id = ?1", [attachment_id], |r| {
                Ok((r.get(0)?, r.get(1)?))
            })
            .optional()?
            .ok_or(CacheError::NotFound)
    }

    pub fn delete_attachment(&self, attachment_id: &str) -> Result<()> {
        self.conn.execute("DELETE FROM attachments WHERE attachment_id = ?1", [attachment_id])?;
        Ok(())
    }

    pub fn has_attachment(&self, attachment_id: &str) -> Result<bool> {
        Ok(self
            .conn
            .query_row("SELECT 1 FROM attachments WHERE attachment_id = ?1", [attachment_id], |_| Ok(()))
            .optional()?
            .is_some())
    }

    /// Anexos do cofre gravados aqui e ainda não enviados ao servidor.
    pub fn attachments_to_upload(&self, vault_id: &str) -> Result<Vec<(String, Vec<u8>)>> {
        let mut st = self
            .conn
            .prepare("SELECT attachment_id, envelope FROM attachments WHERE vault_id = ?1 AND uploaded = 0")?;
        let rows = st.query_map([vault_id], |r| Ok((r.get(0)?, r.get(1)?)))?;
        Ok(rows.collect::<std::result::Result<_, _>>()?)
    }

    pub fn mark_attachment_uploaded(&self, attachment_id: &str) -> Result<()> {
        self.conn.execute("UPDATE attachments SET uploaded = 1 WHERE attachment_id = ?1", [attachment_id])?;
        Ok(())
    }

    /// Guarda um anexo que veio do servidor (já está lá).
    pub fn put_downloaded_attachment(&self, attachment_id: &str, vault_id: &str, envelope: &[u8]) -> Result<()> {
        self.conn.execute(
            "INSERT OR REPLACE INTO attachments (attachment_id, vault_id, envelope, uploaded) VALUES (?1, ?2, ?3, 1)",
            params![attachment_id, vault_id, envelope],
        )?;
        self.conn.execute(
            "DELETE FROM attachment_wants WHERE vault_id = ?1 AND attachment_id = ?2",
            params![vault_id, attachment_id],
        )?;
        Ok(())
    }

    pub fn want_attachment(&self, vault_id: &str, attachment_id: &str) -> Result<()> {
        self.conn.execute(
            "INSERT OR IGNORE INTO attachment_wants (vault_id, attachment_id) VALUES (?1, ?2)",
            params![vault_id, attachment_id],
        )?;
        Ok(())
    }

    pub fn wanted_attachments(&self, vault_id: &str) -> Result<Vec<String>> {
        let mut st = self.conn.prepare("SELECT attachment_id FROM attachment_wants WHERE vault_id = ?1")?;
        let rows = st.query_map([vault_id], |r| r.get(0))?;
        Ok(rows.collect::<std::result::Result<_, _>>()?)
    }

    pub fn drop_attachment_want(&self, vault_id: &str, attachment_id: &str) -> Result<()> {
        self.conn.execute(
            "DELETE FROM attachment_wants WHERE vault_id = ?1 AND attachment_id = ?2",
            params![vault_id, attachment_id],
        )?;
        Ok(())
    }

    // ---- logs, cursores e cabeças ----

    pub fn append_log(&self, vault_id: &str, log: &str, seq: u64, entry: &[u8]) -> Result<()> {
        self.conn.execute(
            "INSERT OR REPLACE INTO logs (vault_id, log, seq, entry) VALUES (?1, ?2, ?3, ?4)",
            params![vault_id, log, seq, entry],
        )?;
        Ok(())
    }

    pub fn log_entries(&self, vault_id: &str, log: &str, after: u64) -> Result<Vec<(u64, Vec<u8>)>> {
        let mut stmt = self
            .conn
            .prepare("SELECT seq, entry FROM logs WHERE vault_id = ?1 AND log = ?2 AND seq > ?3 ORDER BY seq")?;
        let rows = stmt.query_map(params![vault_id, log, after], |r| Ok((r.get(0)?, r.get(1)?)))?;
        Ok(rows.collect::<std::result::Result<_, _>>()?)
    }

    /// Entradas com `seq >= from`, em ordem.
    pub fn log_entries_from(&self, vault_id: &str, log: &str, from: u64) -> Result<Vec<(u64, Vec<u8>)>> {
        let mut stmt = self
            .conn
            .prepare("SELECT seq, entry FROM logs WHERE vault_id = ?1 AND log = ?2 AND seq >= ?3 ORDER BY seq")?;
        let rows = stmt.query_map(params![vault_id, log, from], |r| Ok((r.get(0)?, r.get(1)?)))?;
        Ok(rows.collect::<std::result::Result<_, _>>()?)
    }

    pub fn set_cursor(&self, vault_id: &str, log: &str, cursor: &Cursor) -> Result<()> {
        self.conn.execute(
            "INSERT OR REPLACE INTO cursors (vault_id, log, seq, hash) VALUES (?1, ?2, ?3, ?4)",
            params![vault_id, log, cursor.seq, cursor.hash],
        )?;
        Ok(())
    }

    pub fn cursor(&self, vault_id: &str, log: &str) -> Result<Option<Cursor>> {
        Ok(self
            .conn
            .query_row("SELECT seq, hash FROM cursors WHERE vault_id = ?1 AND log = ?2", params![vault_id, log], |r| {
                Ok(Cursor { seq: r.get(0)?, hash: r.get(1)? })
            })
            .optional()?)
    }

    pub fn put_server_head(&self, vault_id: &str, log: &str, seq: u64, signed: &[u8], received_at: i64) -> Result<()> {
        self.conn.execute(
            "INSERT OR REPLACE INTO server_heads (vault_id, log, seq, signed, received_at) VALUES (?1, ?2, ?3, ?4, ?5)",
            params![vault_id, log, seq, signed, received_at],
        )?;
        Ok(())
    }

    /// A cabeça assinada mais recente recebida para um log.
    pub fn latest_server_head(&self, vault_id: &str, log: &str) -> Result<Option<(u64, Vec<u8>, i64)>> {
        Ok(self
            .conn
            .query_row(
                "SELECT seq, signed, received_at FROM server_heads WHERE vault_id = ?1 AND log = ?2
                 ORDER BY seq DESC LIMIT 1",
                params![vault_id, log],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .optional()?)
    }

    // ---- outbox ----

    pub fn enqueue(&self, e: &OutboxEntry) -> Result<i64> {
        self.conn.execute(
            "INSERT INTO outbox (vault_id, item_id, base_rev, epoch, envelope, deleted, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            params![e.vault_id, e.item_id, e.base_rev, e.epoch, e.envelope, e.deleted, e.created_at],
        )?;
        Ok(self.conn.last_insert_rowid())
    }

    pub fn outbox(&self) -> Result<Vec<OutboxEntry>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, vault_id, item_id, base_rev, epoch, envelope, deleted, created_at FROM outbox ORDER BY id",
        )?;
        let rows = stmt.query_map([], |r| {
            Ok(OutboxEntry {
                id: r.get(0)?,
                vault_id: r.get(1)?,
                item_id: r.get(2)?,
                base_rev: r.get(3)?,
                epoch: r.get(4)?,
                envelope: r.get(5)?,
                deleted: r.get(6)?,
                created_at: r.get(7)?,
            })
        })?;
        Ok(rows.collect::<std::result::Result<_, _>>()?)
    }

    /// Remove da fila todas as alterações pendentes de um item.
    pub fn dequeue_item(&self, vault_id: &str, item_id: &str) -> Result<()> {
        self.conn.execute("DELETE FROM outbox WHERE vault_id = ?1 AND item_id = ?2", params![vault_id, item_id])?;
        Ok(())
    }

    pub fn dequeue(&self, id: i64) -> Result<()> {
        self.conn.execute("DELETE FROM outbox WHERE id = ?1", [id])?;
        Ok(())
    }
}

fn row_to_vault(r: &rusqlite::Row<'_>) -> rusqlite::Result<StoredVault> {
    Ok(StoredVault {
        vault_id: r.get(0)?,
        name_envelope: r.get(1)?,
        epoch: r.get(2)?,
        wrapped_key: r.get(3)?,
        frozen: r.get(4)?,
    })
}

fn row_to_item(r: &rusqlite::Row<'_>) -> rusqlite::Result<StoredItem> {
    Ok(StoredItem {
        vault_id: r.get(0)?,
        item_id: r.get(1)?,
        rev: r.get(2)?,
        epoch: r.get(3)?,
        envelope: r.get(4)?,
        deleted_at: r.get(5)?,
        pending: r.get(6)?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(id: &str, rev: u64, env: &[u8]) -> StoredItem {
        StoredItem {
            vault_id: "v1".into(),
            item_id: id.into(),
            rev,
            epoch: 0,
            envelope: env.to_vec(),
            deleted_at: None,
            pending: false,
        }
    }

    #[test]
    fn creates_schema_in_a_temp_dir_and_reopens() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("cache.db");
        {
            let mut c = Cache::open(&path).unwrap();
            assert_eq!(c.schema_version().unwrap(), MIGRATIONS.len() as u32);
            c.put_item(&item("i1", 1, b"cifrado"), 10, false).unwrap();
        }
        let c = Cache::open(&path).unwrap();
        assert_eq!(c.item("v1", "i1").unwrap().envelope, b"cifrado");
    }

    #[test]
    fn refuses_a_cache_from_a_newer_version() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("cache.db");
        drop(Cache::open(&path).unwrap());
        Connection::open(&path).unwrap().pragma_update(None, "user_version", 999).unwrap();
        assert!(matches!(Cache::open(&path), Err(CacheError::TooNew(999))));
    }

    #[test]
    fn applies_later_migrations_once() {
        let mut c = Cache::in_memory().unwrap();
        let extra: Vec<&str> = MIGRATIONS.iter().copied().chain(["CREATE TABLE extra (x INTEGER);"]).collect();
        c.migrate(&extra).unwrap();
        c.migrate(&extra).unwrap();
        assert_eq!(c.schema_version().unwrap(), MIGRATIONS.len() as u32 + 1);
    }

    #[test]
    fn overwriting_an_item_keeps_the_previous_revision() {
        let mut c = Cache::in_memory().unwrap();
        c.put_item(&item("i1", 1, b"v1"), 10, false).unwrap();
        c.put_item(&item("i1", 2, b"v2"), 20, false).unwrap();
        c.put_item(&item("i1", 3, b"v3"), 30, true).unwrap();
        assert_eq!(c.item("v1", "i1").unwrap().envelope, b"v3");
        let revs = c.revisions("v1", "i1").unwrap();
        assert_eq!(revs.iter().map(|r| r.envelope.as_slice()).collect::<Vec<_>>(), [b"v2".as_slice(), b"v1"]);
        assert!(revs[0].conflict && !revs[1].conflict);
    }

    #[test]
    fn a_conflict_loser_is_not_overwritten_by_a_revision_with_the_same_rev() {
        let mut c = Cache::in_memory().unwrap();
        c.put_item(&item("i1", 2, b"local"), 100, false).unwrap();
        // Merge: a remota (rev 2) arquiva a local perdedora...
        c.put_item(&item("i1", 2, b"remota"), 200, true).unwrap();
        // ...e o resultado do merge (ainda rev 2) arquiva a remota.
        c.put_item(&item("i1", 2, b"merge"), 300, false).unwrap();
        let revs = c.revisions("v1", "i1").unwrap();
        assert_eq!(revs.len(), 1);
        assert_eq!(revs[0].envelope, b"local");
        assert!(revs[0].conflict);
    }

    #[test]
    fn pruning_keeps_recent_and_conflict_revisions() {
        let mut c = Cache::in_memory().unwrap();
        for rev in 1..=10 {
            c.put_item(&item("i1", rev, format!("v{rev}").as_bytes()), rev as i64 * 100, rev == 3).unwrap();
        }
        // 9 revisões antigas (v1..v9). Manter 3, mas a perdedora de um conflito
        // (rev 2, arquivada ao salvar a rev 3 em t=300) é recente o suficiente.
        let removed = c.prune_revisions(3, 250).unwrap();
        let kept: Vec<_> = c.revisions("v1", "i1").unwrap().into_iter().map(|r| r.rev).collect();
        assert_eq!(kept, [9, 8, 7, 2]);
        assert_eq!(removed, 5);
    }

    #[test]
    fn outbox_is_fifo() {
        let c = Cache::in_memory().unwrap();
        let mk = |id: &str| OutboxEntry {
            id: 0,
            vault_id: "v1".into(),
            item_id: id.into(),
            base_rev: Some(1),
            epoch: 0,
            envelope: b"x".to_vec(),
            deleted: false,
            created_at: 1,
        };
        let a = c.enqueue(&mk("a")).unwrap();
        c.enqueue(&mk("b")).unwrap();
        assert_eq!(c.outbox().unwrap().iter().map(|e| e.item_id.as_str()).collect::<Vec<_>>(), ["a", "b"]);
        c.dequeue(a).unwrap();
        assert_eq!(c.outbox().unwrap().len(), 1);
    }

    #[test]
    fn vaults_cursors_heads_and_logs() {
        let c = Cache::in_memory().unwrap();
        c.put_vault(&StoredVault {
            vault_id: "v1".into(),
            name_envelope: None,
            epoch: 2,
            wrapped_key: Some(vec![1]),
            frozen: false,
        })
        .unwrap();
        assert_eq!(c.vault("v1").unwrap().epoch, 2);
        c.set_cursor("v1", "items", &Cursor { seq: 5, hash: vec![9] }).unwrap();
        assert_eq!(c.cursor("v1", "items").unwrap().unwrap().seq, 5);
        c.put_server_head("v1", "items", 4, b"a", 1).unwrap();
        c.put_server_head("v1", "items", 5, b"b", 2).unwrap();
        assert_eq!(c.latest_server_head("v1", "items").unwrap().unwrap().0, 5);
        c.append_log("v1", "members", 1, b"e1").unwrap();
        c.append_log("v1", "members", 2, b"e2").unwrap();
        assert_eq!(c.log_entries("v1", "members", 1).unwrap(), vec![(2, b"e2".to_vec())]);
        c.delete_vault("v1").unwrap();
        assert!(matches!(c.vault("v1"), Err(CacheError::NotFound)));
        assert!(c.cursor("v1", "items").unwrap().is_none());
    }
}
