//! `omapasswd daemon`: o processo que guarda a sessão destravada e atende a
//! GUI, o CLI e a extensão por um socket Unix.

pub mod accounts;
pub mod attachments;
pub mod autolock;
pub mod backups;
pub mod clipboard;
pub mod compromised;
pub mod devices;
pub mod extension;
pub mod harden;
pub mod import;
pub mod lan;
pub mod libfido2;
pub mod omarchy_lock;
pub mod passkeys;
pub mod prompts;
pub mod qr;
pub mod quick;
pub mod roles;
pub mod security_keys;
pub mod server;
pub mod session;
pub mod settings;
pub mod sharing;
pub mod ssh_agent;
pub mod ssh_keys;
pub mod syncloop;
pub mod terminal;
pub mod vaultapi;
pub mod watchtower;
pub mod wifi;
