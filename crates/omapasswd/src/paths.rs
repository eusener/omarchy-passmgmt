//! Onde o omapasswd guarda as coisas.
//!
//! - Socket e estado efêmero: `$XDG_RUNTIME_DIR/omapasswd/` (modo 0700).
//! - Dados por conta (cache cifrado, `device.json`): `$XDG_DATA_HOME/omapasswd/`.
//!
//! `OMAPASSWD_RUNTIME_DIR` e `OMAPASSWD_DATA_DIR` substituem os padrões
//! (testes, instalações paralelas).

use std::path::PathBuf;

pub fn runtime_dir() -> PathBuf {
    if let Ok(dir) = std::env::var("OMAPASSWD_RUNTIME_DIR") {
        return dir.into();
    }
    let base = std::env::var("XDG_RUNTIME_DIR").map(PathBuf::from).unwrap_or_else(|_| {
        // Sem XDG_RUNTIME_DIR (sessão sem logind), usa /tmp com o UID no nome.
        PathBuf::from(format!("/tmp/omapasswd-{}", unsafe { libc::getuid() }))
    });
    base.join("omapasswd")
}

pub fn data_dir() -> PathBuf {
    if let Ok(dir) = std::env::var("OMAPASSWD_DATA_DIR") {
        return dir.into();
    }
    let base = std::env::var("XDG_DATA_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|_| PathBuf::from(std::env::var("HOME").unwrap_or_else(|_| ".".into())).join(".local/share"));
    base.join("omapasswd")
}

pub fn daemon_socket() -> PathBuf {
    runtime_dir().join("daemon.sock")
}

pub fn ssh_agent_socket() -> PathBuf {
    runtime_dir().join("ssh-agent.sock")
}
