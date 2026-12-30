use std::collections::HashMap;
use std::time::Duration;

use zbus::blocking::connection;
use zbus::zvariant::Value;

use crate::Notifier;

/// Avisos pelo serviço de notificações da sessão.
pub struct DbusNotifier;

impl Notifier for DbusNotifier {
    fn notify(&self, title: &str, body: &str) -> Result<(), String> {
        let send = || -> zbus::Result<()> {
            let bus = connection::Builder::session()?.method_timeout(Duration::from_secs(2)).build()?;
            let hints: HashMap<&str, Value> = HashMap::new();
            let actions: Vec<&str> = Vec::new();
            bus.call_method(
                Some("org.freedesktop.Notifications"),
                "/org/freedesktop/Notifications",
                Some("org.freedesktop.Notifications"),
                "Notify",
                &("omapasswd", 0u32, "omapasswd", title, body, actions, hints, -1i32),
            )?;
            Ok(())
        };
        send().map_err(|e| e.to_string())
    }
}
