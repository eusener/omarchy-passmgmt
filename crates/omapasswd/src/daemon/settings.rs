//! Configurações do daemon, gravadas em `<data_dir>/settings.json`.
//!
//! Nada aqui é segredo: são tempos e chaves liga/desliga. O arquivo é lido na
//! partida e regravado (de forma atômica) a cada mudança pela GUI.

use std::path::Path;
use std::time::Duration;

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// Minutos sem uso até travar.
    pub auto_lock_minutes: u64,
    /// Segundos até limpar a área de transferência.
    pub clipboard_clear_secs: u64,
    /// Desbloqueio rápido pela autenticação do sistema.
    pub quick_unlock: bool,
    /// Checagem de senhas vazadas (k-anonimato, só o prefixo do hash sai da máquina).
    pub breach_check: bool,
    /// Backup automático cifrado do cofre.
    pub backups: bool,
    /// Pasta dos backups automáticos (vazia: `~/.local/share/omapasswd/backups`).
    pub backup_dir: String,
    /// Comparação de integridade com outros dispositivos na rede local.
    pub lan_compare: bool,
    /// Ícone do app na bandeja da barra; com ele ligado, fechar a janela só a
    /// esconde, e o app inicia com a sessão em segundo plano.
    pub tray: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            auto_lock_minutes: super::autolock::DEFAULT_AUTO_LOCK.as_secs() / 60,
            clipboard_clear_secs: super::clipboard::DEFAULT_CLEAR_AFTER.as_secs(),
            quick_unlock: false,
            breach_check: true,
            backups: true,
            backup_dir: String::new(),
            lan_compare: true,
            tray: true,
        }
    }
}

impl Settings {
    pub fn load(data_dir: &Path) -> Self {
        std::fs::read(data_dir.join("settings.json"))
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default()
    }

    pub fn save(&self, data_dir: &Path) -> std::io::Result<()> {
        std::fs::create_dir_all(data_dir)?;
        let tmp = data_dir.join("settings.json.tmp");
        std::fs::write(&tmp, serde_json::to_vec_pretty(self).expect("serializa"))?;
        std::fs::rename(tmp, data_dir.join("settings.json"))
    }

    /// Recusa valores que deixariam o cofre aberto demais ou inutilizável.
    pub fn validate(&self) -> Result<(), &'static str> {
        if !(1..=240).contains(&self.auto_lock_minutes) {
            return Err("o bloqueio automático vai de 1 a 240 minutos");
        }
        if !(5..=300).contains(&self.clipboard_clear_secs) {
            return Err("a limpeza da área de transferência vai de 5 a 300 segundos");
        }
        if !self.backup_dir.trim().is_empty() && !Path::new(self.backup_dir.trim()).is_absolute() {
            return Err("a pasta dos backups precisa ser um caminho absoluto");
        }
        Ok(())
    }

    pub fn auto_lock(&self) -> Duration {
        Duration::from_secs(self.auto_lock_minutes * 60)
    }

    pub fn clipboard_clear(&self) -> Duration {
        Duration::from_secs(self.clipboard_clear_secs)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trips_and_fills_missing_fields() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(Settings::load(dir.path()), Settings::default());
        let s = Settings { auto_lock_minutes: 5, breach_check: false, ..Default::default() };
        s.save(dir.path()).unwrap();
        assert_eq!(Settings::load(dir.path()), s);
        std::fs::write(dir.path().join("settings.json"), r#"{"auto_lock_minutes": 2}"#).unwrap();
        let partial = Settings::load(dir.path());
        assert_eq!(partial.auto_lock_minutes, 2);
        assert!(partial.breach_check);
    }

    #[test]
    fn tray_defaults_on_for_old_files() {
        let dir = tempfile::tempdir().unwrap();
        // Um settings.json de antes da opção da bandeja.
        std::fs::write(dir.path().join("settings.json"), r#"{"auto_lock_minutes": 5, "backups": false}"#).unwrap();
        assert!(Settings::load(dir.path()).tray);
        let off = Settings { tray: false, ..Default::default() };
        off.save(dir.path()).unwrap();
        assert!(!Settings::load(dir.path()).tray);
    }

    #[test]
    fn rejects_out_of_range_values() {
        assert!(Settings { auto_lock_minutes: 0, ..Default::default() }.validate().is_err());
        assert!(Settings { clipboard_clear_secs: 1, ..Default::default() }.validate().is_err());
        assert!(Settings::default().validate().is_ok());
    }
}
