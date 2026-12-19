//! Núcleo do omapasswd: criptografia, modelo do cofre, sync e importadores.
//!
//! Este crate não depende de UI nem de APIs do sistema operacional, para ser
//! reaproveitado pelo daemon, pelo servidor e, depois, pelos apps mobile.

pub mod app;
pub mod backup;
pub mod breach;
pub mod crypto;
pub mod import;
pub mod lan;
pub mod net;
pub mod sync;
pub mod vault;
