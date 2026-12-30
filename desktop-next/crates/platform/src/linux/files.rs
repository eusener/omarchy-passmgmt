use std::path::{Path, PathBuf};

use notify::{RecursiveMode, Watcher};

use crate::{Callback, Watch};

pub fn home() -> PathBuf {
    std::env::var_os("HOME").map_or_else(|| PathBuf::from("."), PathBuf::from)
}

pub fn config_dir() -> PathBuf {
    std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .unwrap_or_else(|| home().join(".config"))
}

/// Observa um arquivo pela pasta dele: quem o grava troca o arquivo inteiro, e
/// uma observação no arquivo antigo ficaria muda. Cria a pasta se `create`.
pub fn watch(file: &Path, create: bool, on_change: Callback) -> Option<Watch> {
    let dir = file.parent()?;
    if create {
        let _ = std::fs::create_dir_all(dir);
    }
    let name = file.file_name()?.to_owned();
    let mut watcher = notify::recommended_watcher(move |event: notify::Result<notify::Event>| {
        let Ok(event) = event else { return };
        if !event.kind.is_access() && event.paths.iter().any(|p| p.file_name() == Some(&name)) {
            on_change();
        }
    })
    .ok()?;
    watcher.watch(dir, RecursiveMode::NonRecursive).ok()?;
    Some(Box::new(watcher))
}

/// Grava de uma vez só: quem lê no meio vê o arquivo velho ou o novo inteiro.
pub fn write_atomic(file: &Path, bytes: &[u8]) -> std::io::Result<()> {
    if let Some(dir) = file.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let tmp = file.with_extension(format!("tmp{}", std::process::id()));
    std::fs::write(&tmp, bytes)?;
    std::fs::rename(&tmp, file)
}
