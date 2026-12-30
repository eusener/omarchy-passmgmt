//! Linux: socket Unix, D-Bus, Hyprland e os arquivos do Omarchy.

mod appearance;
mod autostart;
mod files;
mod guard;
mod instance;
mod locale;
mod notifier;
mod prefs;
mod shell;
mod surface;
mod transport;
mod tray;

pub use appearance::PortalTheme;
pub use autostart::XdgAutostart;
pub use guard::harden;
pub use instance::DbusInstance;
pub use locale::OmarchyLocale;
pub use notifier::DbusNotifier;
pub use prefs::FilePrefs;
pub use shell::LinuxShell;
pub use surface::{has_display, modal_options, panel_options, refocus_signal, take};
pub use transport::UnixTransport;
pub use tray::SniTray;
