use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use zbus::blocking::{Connection, MessageIterator, connection};
use zbus::zvariant::{OwnedValue, Value};
use zbus::{MatchRule, message};

use crate::{Callback, SystemTheme, Watch};

const NAME: &str = "org.freedesktop.portal.Desktop";
const PATH: &str = "/org/freedesktop/portal/desktop";
const SETTINGS: &str = "org.freedesktop.portal.Settings";
const KEY: (&str, &str) = ("org.freedesktop.appearance", "color-scheme");

/// O modo claro ou escuro da sessão, pelo portal.
///
/// O portal abre `/proc/<pid>/root` de quem o chama e recusa um processo com
/// [`super::harden`]. Por isso o modo é lido aqui, antes da proteção, e depois só
/// se ouve o sinal de mudança. O gpui, que pergunta mais tarde, não serve.
pub struct PortalTheme {
    dark: Arc<AtomicBool>,
    bus: Option<Connection>,
}

/// 1 é escuro, 2 é claro e 0 é sem preferência.
fn is_dark(value: &Value) -> bool {
    match value {
        Value::Value(inner) => is_dark(inner),
        Value::U32(scheme) => *scheme == 1,
        _ => false,
    }
}

impl PortalTheme {
    pub fn read() -> Self {
        let bus =
            connection::Builder::session().and_then(|b| b.method_timeout(Duration::from_millis(500)).build()).ok();
        let ask = |method| -> zbus::Result<bool> {
            let bus = bus.as_ref().ok_or(zbus::Error::InterfaceNotFound)?;
            let reply = bus.call_method(Some(NAME), PATH, Some(SETTINGS), method, &KEY)?;
            let value: OwnedValue = reply.body().deserialize()?;
            Ok(is_dark(&Value::from(value)))
        };
        // `Read` é o nome nos portais antigos.
        let dark = ask("ReadOne").or_else(|_| ask("Read")).unwrap_or(false);
        Self { dark: Arc::new(AtomicBool::new(dark)), bus }
    }
}

struct Closer(Connection);

impl Drop for Closer {
    fn drop(&mut self) {
        let _ = self.0.clone().close();
    }
}

impl SystemTheme for PortalTheme {
    fn dark(&self) -> bool {
        self.dark.load(Ordering::SeqCst)
    }

    fn watch(&self, on_change: Callback) -> Option<Watch> {
        let bus = self.bus.clone()?;
        let rule = MatchRule::builder()
            .msg_type(message::Type::Signal)
            .sender(NAME)
            .ok()?
            .interface(SETTINGS)
            .ok()?
            .member("SettingChanged")
            .ok()?
            .build();
        let changes = MessageIterator::for_match_rule(rule, &bus, None).ok()?;
        let dark = self.dark.clone();
        std::thread::spawn(move || {
            for message in changes.flatten() {
                let body = message.body();
                let Ok((namespace, key, value)) = body.deserialize::<(String, String, Value)>() else { continue };
                if (namespace.as_str(), key.as_str()) == KEY {
                    dark.store(is_dark(&value), Ordering::SeqCst);
                    on_change();
                }
            }
        });
        Some(Box::new(Closer(bus)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_an_explicit_dark_is_dark() {
        assert!(is_dark(&Value::U32(1)));
        assert!(is_dark(&Value::Value(Box::new(Value::U32(1)))), "`Read` embrulha duas vezes");
        assert!(!is_dark(&Value::U32(2)));
        assert!(!is_dark(&Value::U32(0)));
        assert!(!is_dark(&Value::from("escuro")));
    }
}
