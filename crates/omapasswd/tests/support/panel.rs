//! Painel de desbloqueio falso: o comando que o daemon executa só anota o id
//! do pedido, e o teste faz o papel do painel.

use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::time::Duration;

pub struct FakePanel {
    log: PathBuf,
    pub command: Vec<String>,
}

impl FakePanel {
    pub fn new(dir: &Path) -> Self {
        let log = dir.join("panel.log");
        let script = dir.join("fake-panel");
        std::fs::write(&script, format!("#!/bin/sh\necho \"$1\" >> '{}'\n", log.display())).unwrap();
        std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();
        Self { log, command: vec![script.display().to_string()] }
    }

    /// Os ids de cada partida do painel até agora.
    pub fn launches(&self) -> Vec<String> {
        std::fs::read_to_string(&self.log).unwrap_or_default().lines().map(str::to_owned).collect()
    }

    /// Espera a partida de número `n` (a primeira é 1) e devolve o id.
    pub async fn launch(&self, n: usize) -> String {
        for _ in 0..250 {
            if let Some(id) = self.launches().get(n - 1) {
                return id.clone();
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        panic!("o painel não foi iniciado {n} vez(es)");
    }
}
