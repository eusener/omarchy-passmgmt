//! Qual app desktop cuida do segundo plano: o ícone na bandeja, o início com a
//! sessão, o acesso rápido e os pedidos do daemon. Só um por vez.

use std::ffi::OsStr;
use std::time::{Duration, Instant};

use crate::daemon::settings::Settings;

/// O valor de `Settings::background_app` para o app atual.
pub const CURRENT: &str = "current";
/// O valor para o app novo.
pub const NEXT: &str = "next";

pub const CURRENT_BIN: &str = "omapasswd-gui";
pub const NEXT_BIN: &str = "omapasswd-next";

/// Prazo em que uma falha do app novo na partida abre o atual.
const STARTUP: Duration = Duration::from_secs(10);

/// O app que vale: o novo só conta se está instalado.
pub fn resolve(choice: &str) -> &'static str {
    resolve_in(choice, &std::env::var_os("PATH").unwrap_or_default())
}

fn resolve_in(choice: &str, path: &OsStr) -> &'static str {
    use std::os::unix::fs::PermissionsExt;
    let installed = || {
        std::env::split_paths(path)
            .filter_map(|d| d.join(NEXT_BIN).metadata().ok())
            .any(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
    };
    if choice == NEXT && installed() { NEXT } else { CURRENT }
}

/// Abre o app do segundo plano com `args`. Se o novo falhar ao iniciar, abre o
/// atual com `fallback`. Só volta quando o app novo termina, ou com o motivo
/// de não ter aberto nenhum.
pub async fn open(args: &[&str], fallback: &[&str]) -> Result<(), String> {
    // `OMAPASSWD_GUI` vence a escolha.
    if std::env::var_os("OMAPASSWD_GUI").is_some()
        || resolve(&Settings::load(&crate::paths::data_dir()).background_app) == CURRENT
    {
        return Err(exec_current(args));
    }
    let start = Instant::now();
    // Espera o app até o fim: numa unit do systemd, sair antes o encerraria.
    let failure = match tokio::process::Command::new(NEXT_BIN).args(args).status().await {
        Ok(status) if status.success() => return Ok(()),
        Ok(status) => status.to_string(),
        Err(e) => e.to_string(),
    };
    if start.elapsed() >= STARTUP {
        return Err(format!("{NEXT_BIN} terminou com erro: {failure}"));
    }
    eprintln!("{NEXT_BIN} não abriu ({failure}); abrindo {CURRENT_BIN}");
    Err(exec_current(fallback))
}

/// Troca este processo pelo app atual. Só volta se não conseguir executá-lo.
pub fn exec_current(args: &[&str]) -> String {
    use std::os::unix::process::CommandExt;
    let gui = std::env::var("OMAPASSWD_GUI").unwrap_or_else(|_| CURRENT_BIN.into());
    let e = std::process::Command::new(&gui).args(args).exec();
    format!("não consegui abrir {gui}: {e}")
}

#[cfg(test)]
mod tests {
    use std::os::unix::fs::PermissionsExt;

    use super::*;

    #[test]
    fn next_counts_only_when_installed() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().as_os_str();
        assert_eq!(resolve_in(NEXT, path), CURRENT, "sem o binário");
        let bin = dir.path().join(NEXT_BIN);
        std::fs::write(&bin, "").unwrap();
        std::fs::set_permissions(&bin, std::fs::Permissions::from_mode(0o644)).unwrap();
        assert_eq!(resolve_in(NEXT, path), CURRENT, "sem permissão de execução");
        std::fs::set_permissions(&bin, std::fs::Permissions::from_mode(0o755)).unwrap();
        assert_eq!(resolve_in(NEXT, path), NEXT);
        assert_eq!(resolve_in(CURRENT, path), CURRENT);
        assert_eq!(resolve_in("outro", path), CURRENT);
    }
}
