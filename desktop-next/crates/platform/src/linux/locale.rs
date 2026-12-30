use std::path::PathBuf;

use super::files;
use crate::{Callback, Locale, Watch};

const ENGLISH: &str = "en";

/// O idioma do Omarchy (`~/.config/omarchy/language`) ou, sem ele, o da sessão.
pub struct OmarchyLocale {
    file: PathBuf,
    env: fn(&str) -> Option<String>,
}

impl OmarchyLocale {
    pub fn new() -> Self {
        // O Omarchy lê sempre em ~/.config, sem olhar XDG_CONFIG_HOME.
        Self { file: files::home().join(".config/omarchy/language"), env: |name| std::env::var(name).ok() }
    }
}

impl Default for OmarchyLocale {
    fn default() -> Self {
        Self::new()
    }
}

/// `pt`, `pt-BR`; qualquer outra coisa não é um código.
fn valid(code: &str) -> bool {
    let (language, region) = code.split_once('-').map_or((code, None), |(l, r)| (l, Some(r)));
    (2..=3).contains(&language.len())
        && language.bytes().all(|b| b.is_ascii_lowercase())
        && region.is_none_or(|r| r.len() == 2 && r.bytes().all(|b| b.is_ascii_alphabetic()))
}

/// `pt_BR.UTF-8` → `pt-BR`; `C` e `POSIX` são inglês.
fn from_posix(value: &str) -> String {
    let code = value.split(['.', '@']).next().unwrap_or_default().replace('_', "-");
    if valid(&code) { code } else { ENGLISH.into() }
}

impl Locale for OmarchyLocale {
    fn language(&self) -> String {
        if let Ok(bytes) = std::fs::read(&self.file) {
            let text = String::from_utf8_lossy(&bytes);
            let code = text.lines().next().unwrap_or_default().trim();
            return if valid(code) { code.into() } else { ENGLISH.into() };
        }
        ["LC_ALL", "LC_MESSAGES", "LANG"]
            .iter()
            .filter_map(|name| (self.env)(name))
            .find(|v| !v.is_empty())
            .map_or_else(|| ENGLISH.into(), |v| from_posix(&v))
    }

    fn watch(&self, on_change: Callback) -> Option<Watch> {
        // Sem a pasta do Omarchy não há o que observar, e ela não é nossa.
        files::watch(&self.file, false, on_change)
    }
}

#[cfg(test)]
mod tests {
    use std::sync::{Arc, mpsc};
    use std::time::Duration;

    use super::*;

    #[test]
    fn the_omarchy_file_wins_and_garbage_is_english() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("language");
        let locale = OmarchyLocale { file: file.clone(), env: |_| Some("pt_BR.UTF-8".into()) };
        assert_eq!(locale.language(), "pt-BR", "sem o arquivo, a sessão");
        for (content, expected) in
            [("pt-BR\n", "pt-BR"), ("ja", "ja"), ("", "en"), ("../../etc", "en"), ("pt-BRASIL", "en")]
        {
            std::fs::write(&file, content).unwrap();
            assert_eq!(locale.language(), expected, "{content:?}");
        }
        std::fs::write(&file, [0xff, 0xfe]).unwrap();
        assert_eq!(locale.language(), "en");
    }

    #[test]
    fn the_session_variables_have_an_order() {
        let at = |env| OmarchyLocale { file: "/nao/existe".into(), env }.language();
        assert_eq!(at(|n| (n == "LANG").then(|| "pt_BR.UTF-8".into())), "pt-BR");
        assert_eq!(at(|n| Some(if n == "LC_ALL" { "en_US.UTF-8" } else { "pt_BR.UTF-8" }.into())), "en-US");
        assert_eq!(at(|n| Some(if n == "LC_ALL" { "" } else { "pt_BR" }.into())), "pt-BR", "vazia não conta");
        assert_eq!(at(|_| Some("C.UTF-8".into())), "en");
        assert_eq!(at(|_| None), "en");
    }

    #[test]
    fn a_change_is_noticed_while_running() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("language");
        std::fs::write(&file, "pt-BR").unwrap();
        let locale = OmarchyLocale { file: file.clone(), env: |_| None };
        let (tx, rx) = mpsc::channel();
        let _watch = locale.watch(Arc::new(move || tx.send(()).unwrap_or_default())).unwrap();
        files::write_atomic(&file, b"en").unwrap();
        rx.recv_timeout(Duration::from_secs(1)).unwrap();
        assert_eq!(locale.language(), "en");
    }
}
