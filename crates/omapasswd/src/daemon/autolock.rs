//! Bloqueio automático: por inatividade, ao suspender e ao bloquear a sessão.
//!
//! - **Inatividade:** cada chamada de método (menos `status` e `ping`, que a
//!   GUI usa só para olhar) conta como atividade. Passado o tempo configurado
//!   (padrão de 10 minutos), o cofre trava.
//! - **logind:** `PrepareForSleep(true)` (suspender, hibernar) e o sinal
//!   `Lock` de uma sessão travam o cofre. O sinal não é filtrado pelo
//!   remetente: um processo que forjasse o sinal só conseguiria travar o
//!   cofre, nunca destravar.
//!
//! O bloqueio de tela do Omarchy não passa pelo logind; ele é tratado à parte
//! (`omarchy_lock`).

use std::time::{Duration, Instant};

use futures_util::StreamExt;
use zbus::message::Type;
use zbus::{Connection, MatchRule, MessageStream};

use super::session::Daemon;

/// Tempo padrão de inatividade até travar.
pub const DEFAULT_AUTO_LOCK: Duration = Duration::from_secs(10 * 60);

/// Já passou o tempo de inatividade?
pub fn idle_expired(last_activity: Instant, now: Instant, timeout: Duration) -> bool {
    now.saturating_duration_since(last_activity) >= timeout
}

/// Laço do temporizador de inatividade.
pub async fn run_inactivity(daemon: Daemon, check_every: Duration) {
    loop {
        tokio::time::sleep(check_every).await;
        let expired = {
            let s = daemon.session.lock().await;
            !s.locked() && idle_expired(s.last_activity, Instant::now(), s.auto_lock)
        };
        if expired {
            daemon.lock("inatividade").await;
        }
    }
}

/// Escuta o logind no barramento do sistema (`DBUS_SYSTEM_BUS_ADDRESS` é
/// respeitado). Devolve erro se o barramento não estiver disponível.
pub async fn watch_logind(daemon: Daemon) -> zbus::Result<()> {
    let conn = Connection::system().await?;
    let sleep_rule = MatchRule::builder()
        .msg_type(Type::Signal)
        .interface("org.freedesktop.login1.Manager")
        .member("PrepareForSleep")
        .build()?;
    let lock_rule = MatchRule::builder()
        .msg_type(Type::Signal)
        .interface("org.freedesktop.login1.Session")
        .member("Lock")
        .build()?;
    let mut sleep = MessageStream::for_match_rule(sleep_rule, &conn, None).await?;
    let mut lock = MessageStream::for_match_rule(lock_rule, &conn, None).await?;
    loop {
        tokio::select! {
            Some(Ok(msg)) = sleep.next() => {
                if msg.body().deserialize::<bool>().unwrap_or(false) {
                    daemon.lock("suspensão").await;
                }
            }
            Some(Ok(_)) = lock.next() => {
                daemon.lock("sessão bloqueada").await;
            }
            else => return Ok(()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn inactivity_timer() {
        let t0 = Instant::now();
        let ten = Duration::from_secs(600);
        assert!(!idle_expired(t0, t0 + Duration::from_secs(599), ten));
        assert!(idle_expired(t0, t0 + ten, ten));
        assert!(!idle_expired(t0 + Duration::from_secs(5), t0, ten), "relógio voltando não trava");
    }
}
