//! Telas do app portável. Nada aqui depende do sistema operacional.

pub mod fields;
pub mod i18n;
pub mod icons;
pub mod ipc;
pub mod panel;
pub mod prompt;
pub mod quick;
pub mod secret;
pub mod state;
pub mod store;
pub mod theme;
pub mod unlock;
pub mod window;

#[cfg(test)]
mod panel_tests;
