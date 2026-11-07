//! Autorização do terminal: o CLI precisa de aprovação na GUI, por sessão de
//! terminal, antes de listar itens ou entregar segredos.
//!
//! A sessão é identificada por `(SID, TTY, starttime do líder da sessão)`,
//! lidos de `/proc` a partir do PID do processo que conectou. O `starttime`
//! impede que um PID reaproveitado herde a aprovação. A aprovação vale por 10
//! minutos sem uso e cai quando o cofre trava.

use std::time::{Duration, Instant};

/// Validade de uma aprovação sem uso.
pub const APPROVAL_TTL: Duration = Duration::from_secs(10 * 60);

/// Métodos do terminal que exigem aprovação.
pub const NEEDS_APPROVAL: &[&str] =
    &["vaults", "list", "get", "read", "resolve", "search", "create", "edit", "delete", "totp", "copy"];

/// Uma sessão de terminal.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct TerminalId {
    pub sid: i32,
    pub tty: i64,
    pub leader_start: u64,
}

/// Campos de `/proc/<pid>/stat` depois do nome do comando: (estado, ppid,
/// pgrp, sessão, tty, …, starttime na posição 19).
fn stat_fields(pid: i32) -> Option<Vec<String>> {
    let text = std::fs::read_to_string(format!("/proc/{pid}/stat")).ok()?;
    let after = text.rsplit_once(')')?.1;
    Some(after.split_whitespace().map(str::to_owned).collect())
}

/// A sessão de terminal do processo `pid`.
pub fn terminal_of(pid: i32) -> Option<TerminalId> {
    let f = stat_fields(pid)?;
    let sid: i32 = f.get(3)?.parse().ok()?;
    let tty: i64 = f.get(4)?.parse().ok()?;
    let leader = stat_fields(sid)?;
    let leader_start: u64 = leader.get(19)?.parse().ok()?;
    Some(TerminalId { sid, tty, leader_start })
}

/// Nome do programa líder da sessão (o terminal ou o shell), para a mensagem.
pub fn leader_name(sid: i32) -> String {
    std::fs::read_to_string(format!("/proc/{sid}/comm"))
        .map(|s| s.trim().to_owned())
        .unwrap_or_else(|_| "terminal".into())
}

/// A aprovação ainda vale?
pub fn still_valid(last_use: Instant, now: Instant) -> bool {
    now.saturating_duration_since(last_use) < APPROVAL_TTL
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_current_terminal_session() {
        let me = terminal_of(std::process::id() as i32).expect("/proc legível");
        assert!(me.sid > 0);
        assert_eq!(terminal_of(std::process::id() as i32), Some(me), "estável");
        assert!(terminal_of(i32::MAX).is_none());
    }

    #[test]
    fn approval_expires_after_ten_minutes_without_use() {
        let t0 = Instant::now();
        assert!(still_valid(t0, t0 + Duration::from_secs(599)));
        assert!(!still_valid(t0, t0 + APPROVAL_TTL));
    }
}
