use std::time::Duration;

use zbus::blocking::{Connection, connection};
use zbus::fdo::{RequestNameFlags, RequestNameReply};

use crate::{Callback, Claim, Instance};

const NAME: &str = "dev.omapasswd.Next";
const PATH: &str = "/dev/omapasswd/Next";
const WAIT: Duration = Duration::from_secs(2);

struct Server {
    on_show: Callback,
}

#[zbus::interface(name = "dev.omapasswd.Next")]
impl Server {
    fn show(&self) {
        (self.on_show)();
    }
}

/// O nome no barramento da sessão marca a janela principal.
pub struct DbusInstance {
    name: String,
    connection: Option<Connection>,
}

impl DbusInstance {
    pub fn new() -> Self {
        Self::named(NAME)
    }

    pub fn named(name: &str) -> Self {
        Self { name: name.into(), connection: None }
    }

    fn try_claim(&mut self, on_show: Callback) -> zbus::Result<Claim> {
        // O objeto existe antes do nome: quem vê o nome sempre acha `Show`.
        let connection =
            connection::Builder::session()?.serve_at(PATH, Server { on_show })?.method_timeout(WAIT).build()?;
        match connection.request_name_with_flags(self.name.as_str(), RequestNameFlags::DoNotQueue.into()) {
            Ok(RequestNameReply::PrimaryOwner | RequestNameReply::AlreadyOwner) => {
                self.connection = Some(connection);
                return Ok(Claim::Primary);
            }
            Ok(_) | Err(zbus::Error::NameTaken) => {}
            Err(e) => return Err(e),
        }
        Ok(match connection.call_method(Some(self.name.as_str()), PATH, Some(NAME), "Show", &()) {
            Ok(_) => Claim::Forwarded,
            Err(e) => {
                eprintln!("omapasswd-next: a janela que já está aberta não respondeu ({e})");
                Claim::Unresponsive
            }
        })
    }
}

impl Default for DbusInstance {
    fn default() -> Self {
        Self::new()
    }
}

impl Instance for DbusInstance {
    fn claim(&mut self, on_show: Callback) -> Claim {
        self.try_claim(on_show).unwrap_or_else(|e| {
            eprintln!("omapasswd-next: sem barramento da sessão, sem a conferência de janela única ({e})");
            Claim::Primary
        })
    }
}

#[cfg(test)]
mod tests {
    use std::sync::{Arc, mpsc};

    use super::*;

    #[test]
    fn a_second_window_shows_the_first() {
        if Connection::session().is_err() {
            eprintln!("sem barramento de sessão: use bin/test");
            return;
        }
        let name = format!("dev.omapasswd.Test.p{}", std::process::id());
        let (tx, rx) = mpsc::channel();
        let mut first = DbusInstance::named(&name);
        assert_eq!(first.claim(Arc::new(move || tx.send(()).unwrap_or_default())), Claim::Primary);
        let mut second = DbusInstance::named(&name);
        assert_eq!(second.claim(Arc::new(|| panic!("a segunda não é mostrada"))), Claim::Forwarded);
        rx.recv_timeout(Duration::from_secs(1)).unwrap();
        // Fechar a primeira libera o lugar.
        drop(first);
        assert_eq!(second.claim(Arc::new(|| {})), Claim::Primary);
    }
}
