//! Contas deste dispositivo. O `device.json`, o primeiro acesso e o cadastro
//! moram em `omapasswd_core::app`, comuns ao desktop e ao celular; aqui o
//! desktop grava o arquivo como está (modo 0600), com o [`PlainSealer`].
//!
//! ```text
//! <data_dir>/<account_id>/device.json   servidor, e-mail, Secret Key, chave do servidor fixada,
//!                                        key_record em cache, token de sessão cifrado
//! <data_dir>/<account_id>/cache.db       cache local (só texto cifrado)
//! <data_dir>/CACHEDIR.TAG                para ferramentas de backup pularem a pasta
//! ```

use std::path::Path;

pub use omapasswd_core::app::device::{AccountError, DeviceFile, PlainSealer, account_dir};
pub use omapasswd_core::app::enroll::{FirstAccess, Register};
pub use omapasswd_core::app::now_ms;

/// Contas já configuradas neste dispositivo.
pub fn load_all(data_dir: &Path) -> Vec<DeviceFile> {
    omapasswd_core::app::device::load_all(data_dir, &PlainSealer)
}

/// Grava o `device.json` de forma atômica, modo 0600, e o `CACHEDIR.TAG`.
pub fn save(data_dir: &Path, device: &DeviceFile) -> Result<(), AccountError> {
    omapasswd_core::app::device::save(data_dir, &PlainSealer, device)
}
