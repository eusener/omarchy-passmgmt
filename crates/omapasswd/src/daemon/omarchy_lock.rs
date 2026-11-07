//! Detecção do bloqueio de tela do Omarchy.
//!
//! O Omarchy bloqueia pela própria shell (`omarchy-shell lock`), sem emitir o
//! sinal `Lock` do logind. O Hyprland não informa o bloqueio diretamente, mas
//! um `ext-session-lock` ativo aparece como `LOCK` em `solitaryBlockedBy` de
//! `hyprctl -j monitors`; é o mesmo critério do `omarchy-hyprland-session-locked`.
//!
//! O daemon consulta isso a cada evento do socket de eventos do Hyprland
//! (`.socket2.sock`) e a cada 2 segundos enquanto destravado.

use std::path::PathBuf;
use std::time::Duration;

use tokio::io::AsyncBufReadExt;

use super::session::Daemon;

/// Estado do bloqueio a partir da saída de `hyprctl -j monitors`.
/// `None` quando não dá para decidir (monitor sem workspace ainda).
pub fn session_locked(monitors_json: &str) -> Option<bool> {
    let monitors: Vec<serde_json::Value> = serde_json::from_str(monitors_json).ok()?;
    let blockers = |m: &serde_json::Value| -> Vec<String> {
        m.get("solitaryBlockedBy")
            .and_then(|b| b.as_array())
            .map(|a| a.iter().filter_map(|v| v.as_str().map(str::to_owned)).collect())
            .unwrap_or_default()
    };
    if monitors.iter().any(|m| blockers(m).iter().any(|b| b == "LOCK")) {
        return Some(true);
    }
    // O Hyprland para no primeiro motivo; num monitor sem workspace, a ausência
    // de LOCK não quer dizer nada.
    if monitors.iter().any(|m| !blockers(m).iter().any(|b| b == "WORKSPACE")) {
        return Some(false);
    }
    None
}

/// Socket de eventos do Hyprland desta sessão, se houver.
pub fn hyprland_events_socket() -> Option<PathBuf> {
    let sig = std::env::var("HYPRLAND_INSTANCE_SIGNATURE").ok()?;
    let runtime = std::env::var("XDG_RUNTIME_DIR").ok()?;
    let p = PathBuf::from(runtime).join("hypr").join(sig).join(".socket2.sock");
    p.exists().then_some(p)
}

async fn query() -> Option<bool> {
    let out = tokio::process::Command::new("hyprctl").args(["-j", "monitors"]).output().await.ok()?;
    out.status.success().then(|| session_locked(&String::from_utf8_lossy(&out.stdout))).flatten()
}

/// Vigia o bloqueio do Omarchy. Devolve `false` de imediato se não houver
/// Hyprland (o app mostra "travar com a tela: inativo").
pub async fn watch(daemon: Daemon) -> bool {
    let Some(socket) = hyprland_events_socket() else {
        return false;
    };
    daemon.session.lock().await.screen_lock_integration = true;
    let (tx, mut rx) = tokio::sync::mpsc::channel::<()>(16);
    tokio::spawn(async move {
        if let Ok(stream) = tokio::net::UnixStream::connect(&socket).await {
            let mut lines = tokio::io::BufReader::new(stream).lines();
            while let Ok(Some(_)) = lines.next_line().await {
                let _ = tx.try_send(());
            }
        }
    });
    let mut tick = tokio::time::interval(Duration::from_secs(2));
    loop {
        tokio::select! {
            _ = tick.tick() => {}
            Some(()) = rx.recv() => {}
        }
        if daemon.session.lock().await.locked() {
            continue;
        }
        if query().await == Some(true) {
            daemon.lock("tela bloqueada").await;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_hyprctl_monitors() {
        // Saída real desta máquina, destravada.
        let unlocked = r#"[{"name":"eDP-1","solitaryBlockedBy":["WINDOWED","CANDIDATE"]}]"#;
        assert_eq!(session_locked(unlocked), Some(false));
        let locked =
            r#"[{"name":"eDP-1","solitaryBlockedBy":["LOCK"]},{"name":"HDMI-A-1","solitaryBlockedBy":["WORKSPACE"]}]"#;
        assert_eq!(session_locked(locked), Some(true));
        let undecided = r#"[{"name":"eDP-1","solitaryBlockedBy":["WORKSPACE"]}]"#;
        assert_eq!(session_locked(undecided), None);
        assert_eq!(session_locked("lixo"), None);
        assert_eq!(session_locked(r#"[{"name":"eDP-1"}]"#), Some(false));
    }
}
