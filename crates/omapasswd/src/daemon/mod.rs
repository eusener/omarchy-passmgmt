//! `omapasswd daemon`: o processo que guarda a sessão destravada e atende a
//! GUI, o CLI e a extensão por um socket Unix.

pub mod accounts;
pub mod autolock;
pub mod clipboard;
pub mod compromised;
pub mod devices;
pub mod harden;
pub mod lan;
pub mod omarchy_lock;
pub mod prompts;
pub mod qr;
pub mod quick;
pub mod roles;
pub mod server;
pub mod session;
pub mod settings;
pub mod sharing;
pub mod terminal;
pub mod vaultapi;
