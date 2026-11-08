//! QR codes: gerar (SVG, para a tela e para o PDF do Emergency Kit) e ler, de
//! um arquivo, de uma região da tela (`slurp` + `grim`) ou da câmera (`ffmpeg`).

use std::path::{Path, PathBuf};
use std::time::Duration;

use tokio::process::Command;

#[derive(Debug, thiserror::Error)]
pub enum QrError {
    #[error("falta a ferramenta {0}: instale o pacote correspondente")]
    MissingTool(&'static str),
    #[error("seleção cancelada")]
    Cancelled,
    #[error("nenhum QR code encontrado na imagem")]
    NotFound,
    #[error("a câmera não respondeu: {0}")]
    Camera(String),
    #[error("imagem: {0}")]
    Image(String),
    #[error(transparent)]
    Io(#[from] std::io::Error),
}

/// SVG do QR, em módulos pretos sobre fundo branco (o leitor precisa de contraste).
pub fn encode_svg(text: &str) -> Result<String, QrError> {
    let code = qrcode::QrCode::with_error_correction_level(text, qrcode::EcLevel::M)
        .map_err(|e| QrError::Image(e.to_string()))?;
    Ok(code.render::<qrcode::render::svg::Color>().quiet_zone(true).min_dimensions(256, 256).build())
}

/// Lê o primeiro QR de uma imagem PNG ou JPEG.
pub fn decode_file(path: &Path) -> Result<String, QrError> {
    let img = image::open(path).map_err(|e| QrError::Image(e.to_string()))?.to_luma8();
    let mut prepared = rqrr::PreparedImage::prepare(img);
    for grid in prepared.detect_grids() {
        if let Ok((_, text)) = grid.decode() {
            return Ok(text);
        }
    }
    Err(QrError::NotFound)
}

fn scratch(name: &str) -> PathBuf {
    crate::paths::runtime_dir().join(name)
}

async fn run(tool: &'static str, args: &[&str]) -> Result<std::process::Output, QrError> {
    match Command::new(tool).args(args).output().await {
        Ok(o) => Ok(o),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Err(QrError::MissingTool(tool)),
        Err(e) => Err(e.into()),
    }
}

/// O usuário seleciona a região com o QR (o Kit aberto num visualizador, ou
/// o QR de pareamento mostrado em outra janela).
pub async fn scan_screen() -> Result<String, QrError> {
    let sel = run("slurp", &[]).await?;
    if !sel.status.success() {
        return Err(QrError::Cancelled);
    }
    let geometry = String::from_utf8_lossy(&sel.stdout).trim().to_owned();
    let file = scratch("qr-screen.png");
    let shot = run("grim", &["-g", &geometry, file.to_str().unwrap_or_default()]).await?;
    let result = if shot.status.success() { decode_file(&file) } else { Err(QrError::Cancelled) };
    let _ = std::fs::remove_file(&file);
    result
}

/// Tenta ler o QR pela câmera por até `timeout`, um quadro por vez.
pub async fn scan_camera(timeout: Duration) -> Result<String, QrError> {
    let file = scratch("qr-camera.png");
    let path = file.to_str().unwrap_or_default().to_owned();
    let deadline = tokio::time::Instant::now() + timeout;
    let result = loop {
        let o =
            run("ffmpeg", &["-loglevel", "error", "-f", "v4l2", "-i", "/dev/video0", "-frames:v", "1", "-y", &path])
                .await?;
        if !o.status.success() {
            break Err(QrError::Camera(String::from_utf8_lossy(&o.stderr).trim().to_owned()));
        }
        match decode_file(&file) {
            Ok(text) => break Ok(text),
            Err(QrError::NotFound) if tokio::time::Instant::now() < deadline => continue,
            Err(e) => break Err(e),
        }
    };
    let _ = std::fs::remove_file(&file);
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encodes_and_decodes_a_pairing_qr() {
        let text = "omapasswd-pair:1:https://senhas.exemplo.com|abc|hash|secret";
        let code = qrcode::QrCode::new(text).unwrap();
        let img = code.render::<image::Luma<u8>>().quiet_zone(true).min_dimensions(300, 300).build();
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("qr.png");
        img.save(&path).unwrap();
        assert_eq!(decode_file(&path).unwrap(), text);
        assert!(encode_svg(text).unwrap().starts_with("<?xml"));
    }

    #[test]
    fn image_without_qr_is_reported() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("blank.png");
        image::GrayImage::from_pixel(64, 64, image::Luma([255])).save(&path).unwrap();
        assert!(matches!(decode_file(&path), Err(QrError::NotFound)));
    }

    /// Imagem fixa, gerada fora do projeto: o QR que um site mostra ao ligar o 2FA.
    #[test]
    fn reads_a_totp_qr_from_a_fixed_image() {
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/totp-qr.png");
        let text = decode_file(&path).unwrap();
        assert!(text.starts_with("otpauth://totp/Exemplo:"), "{text}");
        let totp = omapasswd_core::vault::totp::Totp::parse(&text).unwrap();
        assert_eq!(totp.issuer.as_deref(), Some("Exemplo"));
        assert_eq!(totp.account.as_deref(), Some("ana@exemplo.com"));
    }

    #[tokio::test]
    async fn a_missing_tool_is_named() {
        let e = run("omapasswd-ferramenta-inexistente", &[]).await.unwrap_err();
        assert!(matches!(e, QrError::MissingTool("omapasswd-ferramenta-inexistente")));
        assert!(e.to_string().contains("omapasswd-ferramenta-inexistente"));
    }
}
