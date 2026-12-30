use std::io;
use std::path::PathBuf;

use super::files;
use crate::Autostart;

/// O pacote instala o início com a sessão em `/etc/xdg/autostart`; um arquivo do
/// usuário com o mesmo nome e `Hidden=true` o desliga. O app atual usa o mesmo.
pub struct XdgAutostart {
    file: PathBuf,
}

impl XdgAutostart {
    pub fn new() -> Self {
        Self { file: files::config_dir().join("autostart/omapasswd.desktop") }
    }
}

impl Default for XdgAutostart {
    fn default() -> Self {
        Self::new()
    }
}

impl Autostart for XdgAutostart {
    fn enabled(&self) -> bool {
        !std::fs::read_to_string(&self.file).is_ok_and(|s| s.lines().any(|l| l.trim() == "Hidden=true"))
    }

    fn set_enabled(&self, on: bool) -> io::Result<()> {
        if on == self.enabled() {
            Ok(())
        } else if on {
            std::fs::remove_file(&self.file)
        } else {
            files::write_atomic(
                &self.file,
                b"[Desktop Entry]\nType=Application\nName=omapasswd\nExec=omapasswd tray\nHidden=true\n",
            )
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_hidden_user_file_turns_it_off() {
        let dir = tempfile::tempdir().unwrap();
        let a = XdgAutostart { file: dir.path().join("autostart/omapasswd.desktop") };
        assert!(a.enabled());
        a.set_enabled(false).unwrap();
        assert!(!a.enabled());
        a.set_enabled(true).unwrap();
        assert!(a.enabled() && !a.file.exists());
        std::fs::write(&a.file, "[Desktop Entry]\nExec=outro\n").unwrap();
        a.set_enabled(true).unwrap();
        assert!(a.file.exists(), "um arquivo do usuário que não desliga fica");
    }
}
