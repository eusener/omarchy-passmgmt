//! O QR do Emergency Kit desenhado pelo app: a matriz vem daqui, com o mesmo
//! codificador do desktop.

use crate::FfiError;

/// Uma matriz quadrada de módulos, linha por linha: 1 é escuro.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct QrMatrix {
    pub size: u32,
    pub modules: Vec<u8>,
}

#[uniffi::export]
pub fn qr_matrix(text: String) -> Result<QrMatrix, FfiError> {
    let code = qrcode::QrCode::with_error_correction_level(text.as_bytes(), qrcode::EcLevel::M)
        .map_err(|e| FfiError::Invalid { detail: e.to_string() })?;
    let size = code.width() as u32;
    let modules = code.to_colors().into_iter().map(|c| u8::from(c == qrcode::Color::Dark)).collect();
    Ok(QrMatrix { size, modules })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matriz_quadrada_com_marcas_de_posicao() {
        let m = qr_matrix("omapasswd-kit:1:https://passwd.exemplo|ana@exemplo.com|A3-XXXX".into()).unwrap();
        assert_eq!(m.modules.len(), (m.size * m.size) as usize);
        // O canto de cima à esquerda é escuro (marca de posição) e o módulo
        // logo depois da marca, na linha 0, é claro (separador).
        assert_eq!(m.modules[0], 1);
        assert_eq!(m.modules[7], 0);
    }
}
