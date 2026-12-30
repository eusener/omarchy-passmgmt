use std::io;
use std::path::PathBuf;

use serde_json::{Value, json};

use super::files;
use crate::{Callback, Prefs, ThemePreference, Watch};

/// `~/.config/omapasswd/desktop-next.json`.
pub struct FilePrefs {
    file: PathBuf,
}

impl FilePrefs {
    pub fn new() -> Self {
        Self::at(files::config_dir().join("omapasswd/desktop-next.json"))
    }

    pub fn at(file: PathBuf) -> Self {
        Self { file }
    }

    /// Ausente ou corrompido vale como vazio.
    fn read(&self) -> Value {
        std::fs::read(&self.file)
            .ok()
            .and_then(|b| serde_json::from_slice::<Value>(&b).ok())
            .filter(Value::is_object)
            .unwrap_or_else(|| json!({}))
    }
}

impl Default for FilePrefs {
    fn default() -> Self {
        Self::new()
    }
}

impl Prefs for FilePrefs {
    fn theme(&self) -> ThemePreference {
        match self.read()["theme"].as_str() {
            Some("light") => ThemePreference::Light,
            Some("dark") => ThemePreference::Dark,
            _ => ThemePreference::System,
        }
    }

    fn set_theme(&self, theme: ThemePreference) -> io::Result<()> {
        let mut all = self.read();
        all["theme"] = json!(match theme {
            ThemePreference::System => "system",
            ThemePreference::Light => "light",
            ThemePreference::Dark => "dark",
        });
        files::write_atomic(&self.file, all.to_string().as_bytes())
    }

    fn watch(&self, on_change: Callback) -> Option<Watch> {
        files::watch(&self.file, true, on_change)
    }
}

#[cfg(test)]
mod tests {
    use std::sync::{Arc, mpsc};
    use std::time::Duration;

    use super::*;

    #[test]
    fn missing_and_corrupt_files_mean_system() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("a/prefs.json");
        let prefs = FilePrefs::at(file.clone());
        assert_eq!(prefs.theme(), ThemePreference::System);
        prefs.set_theme(ThemePreference::Dark).unwrap();
        assert_eq!(prefs.theme(), ThemePreference::Dark);
        for bad in ["", "{", "[1]", r#"{"theme": 3}"#, r#"{"theme": "azul"}"#] {
            std::fs::write(&file, bad).unwrap();
            assert_eq!(prefs.theme(), ThemePreference::System, "{bad}");
        }
        // E gravar por cima de um corrompido funciona.
        std::fs::write(&file, "{").unwrap();
        prefs.set_theme(ThemePreference::Light).unwrap();
        assert_eq!(prefs.theme(), ThemePreference::Light);
    }

    #[test]
    fn another_process_hears_about_a_change() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("prefs.json");
        let (tx, rx) = mpsc::channel();
        let reader = FilePrefs::at(file.clone());
        let _watch = reader.watch(Arc::new(move || tx.send(()).unwrap_or_default())).unwrap();
        FilePrefs::at(file).set_theme(ThemePreference::Dark).unwrap();
        rx.recv_timeout(Duration::from_secs(1)).expect("avisado em até 1 segundo");
        assert_eq!(reader.theme(), ThemePreference::Dark);
    }
}
