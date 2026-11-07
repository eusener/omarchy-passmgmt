//! Área de transferência do Wayland, pelo daemon.
//!
//! O app Qt não pode copiar por conta própria: no Wayland o conteúdo some
//! quando a janela que copiou fecha, o que quebraria o acesso rápido. O daemon
//! usa `wl-copy --sensitive`, que mantém o conteúdo depois de a janela fechar
//! e marca o segredo para gerenciadores de histórico não guardarem. Depois do
//! tempo configurado, limpa a área de transferência, mas só se ela ainda
//! contiver o segredo: se o usuário copiou outra coisa, nada é apagado.

use std::time::Duration;

use sha2::{Digest, Sha256};
use tokio::io::AsyncWriteExt;
use tokio::process::Command;

/// Tempo padrão até limpar.
pub const DEFAULT_CLEAR_AFTER: Duration = Duration::from_secs(90);

#[derive(Debug, thiserror::Error)]
pub enum ClipboardError {
    #[error("área de transferência indisponível: sem sessão Wayland (WAYLAND_DISPLAY ausente)")]
    NoWayland,
    #[error("não foi possível executar o wl-copy (instale o pacote wl-clipboard): {0}")]
    Tool(std::io::Error),
    #[error("o wl-copy falhou")]
    Failed,
}

fn digest(s: &[u8]) -> [u8; 32] {
    Sha256::digest(s).into()
}

/// Copia `secret` e agenda a limpeza.
pub async fn copy(secret: &str, clear_after: Duration) -> Result<(), ClipboardError> {
    if std::env::var_os("WAYLAND_DISPLAY").is_none() {
        return Err(ClipboardError::NoWayland);
    }
    let mut child = Command::new("wl-copy")
        .arg("--sensitive")
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .map_err(ClipboardError::Tool)?;
    let mut stdin = child.stdin.take().ok_or(ClipboardError::Failed)?;
    stdin.write_all(secret.as_bytes()).await.map_err(ClipboardError::Tool)?;
    drop(stdin);
    // O wl-copy faz fork e fica servindo o conteúdo; o processo pai sai logo.
    let status = child.wait().await.map_err(ClipboardError::Tool)?;
    if !status.success() {
        return Err(ClipboardError::Failed);
    }
    let expected = digest(secret.as_bytes());
    tokio::spawn(async move {
        tokio::time::sleep(clear_after).await;
        let current = Command::new("wl-paste").arg("--no-newline").output().await;
        if let Ok(out) = current
            && digest(&out.stdout) == expected
        {
            let _ = Command::new("wl-copy").arg("--clear").status().await;
        }
    });
    Ok(())
}
