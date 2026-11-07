//! Notificações de cofre alterado por Server-Sent Events.
//!
//! O servidor é uma instância só, então um `tokio::broadcast` em memória
//! basta. Cada evento diz só "o cofre X mudou no log Y até a seq N"; o cliente
//! sincroniza em seguida. A filiação é conferida a cada evento, para que uma
//! conta removida deixe de ser avisada.

use std::convert::Infallible;
use std::time::Duration;

use axum::extract::State;
use axum::response::sse::{Event, KeepAlive, Sse};
use futures_util::{Stream, StreamExt};
use serde::Serialize;
use tokio_stream::wrappers::BroadcastStream;

use crate::AppState;
use crate::auth::Auth;
use crate::error::{ApiError, ApiResult};

/// "O cofre mudou."
#[derive(Debug, Clone, Serialize)]
pub struct VaultEvent {
    pub vault_id: String,
    pub log: &'static str,
    pub seq: u64,
}

pub fn notify(state: &AppState, vault_id: &str, log: &'static str, seq: u64) {
    if let Some(tx) = &state.events {
        let _ = tx.send(VaultEvent {
            vault_id: vault_id.to_owned(),
            log,
            seq,
        });
    }
}

/// `GET /v1/events`
pub async fn stream(
    State(state): State<AppState>,
    auth: Auth,
) -> ApiResult<Sse<impl Stream<Item = Result<Event, Infallible>>>> {
    let tx = state.events.clone().ok_or(ApiError::NotFound)?;
    let pool = state.pool.clone();
    let account = auth.account_id;
    let stream = BroadcastStream::new(tx.subscribe()).filter_map(move |ev| {
        let pool = pool.clone();
        let account = account.clone();
        async move {
            let ev = ev.ok()?;
            let client = pool.get().await.ok()?;
            let member = client
                .query_opt(
                    "SELECT 1 FROM vault_members WHERE vault_id = $1 AND account_id = $2",
                    &[&ev.vault_id, &account],
                )
                .await
                .ok()?
                .is_some();
            member.then(|| {
                Ok(Event::default()
                    .event("vault")
                    .data(serde_json::to_string(&ev).unwrap_or_default()))
            })
        }
    });
    Ok(Sse::new(stream).keep_alive(KeepAlive::new().interval(Duration::from_secs(25))))
}
