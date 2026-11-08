//! Sync em segundo plano. Com o cofre destravado, o daemon:
//!
//! - sincroniza logo depois de cada alteração local (agrupando as que
//!   chegam juntas), para que ela chegue aos outros dispositivos em segundos;
//! - ouve o canal de avisos do servidor (`/v1/events`) e sincroniza quando
//!   outro dispositivo ou membro muda um cofre;
//! - sincroniza de qualquer modo a cada `POLL`, e espera mais quando está
//!   offline.

use std::time::Duration;

use futures_util::future::{FutureExt, select_all};

use super::session::Daemon;

/// Intervalo máximo entre dois syncs com o cofre destravado.
pub const POLL: Duration = Duration::from_secs(60);
const OFFLINE_RETRY: Duration = Duration::from_secs(30);
/// Janela para juntar alterações feitas em sequência num sync só.
const DEBOUNCE: Duration = Duration::from_millis(300);

/// Métodos que mudam algo que precisa subir ao servidor (ou que destravam,
/// quando vale buscar o que mudou enquanto o cofre estava travado).
pub const CHANGES: &[&str] = &[
    "unlock",
    "unlock.quick",
    "unlock.fido2",
    "account.add",
    "create",
    "edit",
    "delete",
    "item.save",
    "history.restore",
    "trash.restore",
    "recovery_code.mark",
    "save_login",
    "update_login",
    "passkey.create",
    "ssh.generate",
    "ssh.import",
    "wifi.backup",
    "watchtower.ignore",
    "import.commit",
    "backup.restore",
    "attachment.add",
    "attachment.remove",
];

pub async fn run(d: Daemon, poll: Duration) {
    loop {
        if d.session.lock().await.locked() {
            tokio::select! {
                _ = d.sync_kick.notified() => {}
                _ = tokio::time::sleep(Duration::from_secs(5)) => {}
            }
            continue;
        }
        let offline = match d.sync_all().await {
            Ok(serde_json::Value::Array(list)) => {
                !list.is_empty() && list.iter().all(|r| r.get("offline").and_then(|o| o.as_bool()) == Some(true))
            }
            _ => true,
        };
        let apis: Vec<omapasswd_core::sync::Api> =
            d.session.lock().await.accounts.values().filter_map(|a| a.events_api.clone()).collect();
        let wait = if offline { OFFLINE_RETRY } else { poll };
        let server_changed = async {
            if apis.is_empty() || offline {
                std::future::pending::<()>().await;
            }
            let watchers = apis.iter().map(|api| api.wait_for_change(wait).boxed());
            // Sem canal de avisos (servidor antigo, proxy que corta a conexão):
            // não vira um laço apertado, espera o intervalo normal.
            if select_all(watchers).await.0 == omapasswd_core::sync::Wake::Unavailable {
                tokio::time::sleep(wait).await;
            }
        };
        tokio::select! {
            _ = d.sync_kick.notified() => tokio::time::sleep(DEBOUNCE).await,
            _ = server_changed => {}
            _ = tokio::time::sleep(wait) => {}
        }
    }
}
