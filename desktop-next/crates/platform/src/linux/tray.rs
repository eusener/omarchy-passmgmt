use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use ksni::blocking::{Handle, TrayMethods};
use zbus::blocking::{Connection, fdo::DBusProxy};
use zbus::fdo::RequestNameReply;

use crate::{Tray, TrayAction, TrayHandle, TrayState};

/// Só quem tem este nome mostra ícone: os dois apps desktop o disputam.
const NAME: &str = "dev.omapasswd.Tray";
/// A barra que mostra os ícones.
const WATCHER: &str = "org.kde.StatusNotifierWatcher";

/// Quanto a barra tem para tirar o ícone.
const BAR_WAIT: Duration = Duration::from_secs(1);

type OnAction = Arc<dyn Fn(TrayAction) + Send + Sync>;

pub struct SniTray {
    name: String,
}

impl SniTray {
    pub fn new() -> Self {
        Self { name: NAME.into() }
    }
}

impl Default for SniTray {
    fn default() -> Self {
        Self::new()
    }
}

struct Icon {
    state: TrayState,
    on_action: OnAction,
}

impl ksni::Tray for Icon {
    fn id(&self) -> String {
        "omapasswd-next".into()
    }
    fn title(&self) -> String {
        self.state.title.clone()
    }
    fn icon_name(&self) -> String {
        if self.state.locked { "changes-prevent-symbolic" } else { "changes-allow-symbolic" }.into()
    }
    fn tool_tip(&self) -> ksni::ToolTip {
        ksni::ToolTip { title: self.state.title.clone(), ..Default::default() }
    }
    fn activate(&mut self, _x: i32, _y: i32) {
        (self.on_action)(TrayAction::Toggle);
    }
    fn menu(&self) -> Vec<ksni::MenuItem<Self>> {
        let entry = |(action, label): &(TrayAction, String)| {
            let action = *action;
            ksni::menu::StandardItem {
                label: label.clone(),
                // Travado, não há o que sincronizar.
                enabled: action != TrayAction::Sync || !self.state.locked,
                activate: Box::new(move |icon: &mut Self| (icon.on_action)(action)),
                ..Default::default()
            }
            .into()
        };
        let mut menu = Vec::new();
        for item in &self.state.items {
            if item.0 == TrayAction::Quit {
                menu.push(ksni::MenuItem::Separator);
            }
            menu.push(entry(item));
        }
        menu
    }
}

struct Shown {
    handle: Arc<std::sync::Mutex<Option<Handle<Icon>>>>,
    state: Arc<std::sync::Mutex<TrayState>>,
    owned: Arc<AtomicBool>,
    closed: Arc<AtomicBool>,
    bus: Connection,
    name: String,
}

impl Tray for SniTray {
    fn show(&self, state: TrayState, on_action: OnAction) -> Result<Box<dyn TrayHandle>, String> {
        let text = |e: zbus::Error| e.to_string();
        let bus = Connection::session().map_err(text)?;
        let dbus = DBusProxy::new(&bus).map_err(text)?;
        // Antes de pedir o nome, para não perder o aviso.
        let mut acquired = dbus.receive_name_acquired().map_err(text)?;
        let owned = Arc::new(AtomicBool::new(false));
        let state = Arc::new(std::sync::Mutex::new(state));
        let shown = Shown {
            handle: Arc::default(),
            state: state.clone(),
            owned: owned.clone(),
            closed: Arc::default(),
            bus: bus.clone(),
            name: self.name.clone(),
        };
        let (handle, closed) = (shown.handle.clone(), shown.closed.clone());
        let start = move || {
            let mut handle = handle.lock().unwrap_or_else(|e| e.into_inner());
            if handle.is_none() && !closed.load(Ordering::SeqCst) {
                let state = state.lock().unwrap_or_else(|e| e.into_inner()).clone();
                let icon = Icon { state, on_action: on_action.clone() };
                // Sem barra agora, o ícone aparece quando ela subir.
                *handle = Some(icon.assume_sni_available(true).spawn().map_err(|e| e.to_string())?);
                owned.store(true, Ordering::SeqCst);
            }
            Ok::<_, String>(())
        };
        // Sem opções (as do zbus tomariam o nome): se o outro app ainda tem o ícone, este espera a vez.
        match bus.request_name_with_flags(self.name.as_str(), enumflags2::BitFlags::empty()) {
            Ok(RequestNameReply::PrimaryOwner | RequestNameReply::AlreadyOwner) => start()?,
            Ok(_) => {
                let name = self.name.clone();
                std::thread::spawn(move || {
                    for signal in acquired.by_ref() {
                        if signal.args().is_ok_and(|a| a.name.as_str() == name) {
                            if let Err(e) = start() {
                                eprintln!("omapasswd-next: sem ícone na bandeja: {e}");
                            }
                            return;
                        }
                    }
                });
            }
            Err(e) => return Err(e.to_string()),
        }
        Ok(Box::new(shown))
    }
}

impl TrayHandle for Shown {
    fn update(&self, state: TrayState) {
        *self.state.lock().unwrap_or_else(|e| e.into_inner()) = state.clone();
        if let Some(handle) = &*self.handle.lock().unwrap_or_else(|e| e.into_inner()) {
            handle.update(|icon| icon.state = state);
        }
    }

    fn active(&self) -> bool {
        let bar = || DBusProxy::new(&self.bus)?.name_has_owner(WATCHER.try_into()?).map_err(zbus::Error::from);
        self.owned.load(Ordering::SeqCst) && bar().unwrap_or(false)
    }
}

impl Drop for Shown {
    fn drop(&mut self) {
        let icon = {
            let mut handle = self.handle.lock().unwrap_or_else(|e| e.into_inner());
            // Quem ainda espera a vez não mostra mais nada.
            self.closed.store(true, Ordering::SeqCst);
            handle.take()
        };
        if let Some(icon) = icon {
            // Uma barra travada não prende o app.
            let (done, wait) = std::sync::mpsc::channel();
            std::thread::spawn(move || {
                icon.shutdown().wait();
                let _ = done.send(());
            });
            let _ = wait.recv_timeout(BAR_WAIT);
        }
        // O ícone sai antes do nome: nunca há dois.
        let _ = self.bus.release_name(self.name.as_str());
        let _ = self.bus.clone().close();
    }
}

#[cfg(test)]
mod tests {
    use std::time::Instant;

    use super::*;

    fn wait(what: &str, ok: impl Fn() -> bool) {
        let start = Instant::now();
        while !ok() {
            assert!(start.elapsed() < Duration::from_secs(3), "{what}");
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    /// Uma barra que só anota os ícones que se registram.
    #[derive(Default)]
    struct Bar(Arc<std::sync::Mutex<Vec<String>>>);

    #[zbus::interface(name = "org.kde.StatusNotifierWatcher")]
    impl Bar {
        fn register_status_notifier_item(&self, service: String) {
            self.0.lock().unwrap().push(service);
        }
        #[zbus(property)]
        fn is_status_notifier_host_registered(&self) -> bool {
            true
        }
    }

    #[test]
    fn the_icon_waits_for_the_other_app_to_leave() {
        if Connection::session().is_err() {
            eprintln!("sem barramento de sessão: use bin/test");
            return;
        }
        let tray = SniTray { name: format!("dev.omapasswd.TestTray.p{}", std::process::id()) };
        let state =
            TrayState { locked: true, title: "omapasswd".into(), items: vec![(TrayAction::Quit, "Sair".into())] };
        let first = tray.show(state.clone(), Arc::new(|_| {})).unwrap();
        assert!(!first.active(), "sem barra, ninguém vê o ícone");
        let icons = Bar::default();
        let registered = icons.0.clone();
        let bar = Connection::session().unwrap();
        bar.object_server().at("/StatusNotifierWatcher", icons).unwrap();
        bar.request_name(WATCHER).unwrap();
        wait("a barra que chega depois mostra o ícone", || first.active() && registered.lock().unwrap().len() == 1);
        let second = tray.show(state.clone(), Arc::new(|_| {})).unwrap();
        assert!(!second.active(), "um ícone só");
        second.update(TrayState { locked: false, ..state });
        drop(first);
        wait("o segundo assume", || second.active() && registered.lock().unwrap().len() == 2);
    }
}
