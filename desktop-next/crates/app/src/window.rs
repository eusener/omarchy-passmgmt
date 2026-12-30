//! O processo da janela principal: uma por sessão, com o ícone na bandeja quando
//! este app cuida do segundo plano.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};

use gpui_kit::component::Theme;
use gpui_kit::{AnyWindowHandle, App, AppContext, Entity, px, size};
use omapasswd_next_platform::{Claim, Instance, Shell, Tray, TrayAction, TrayHandle, TrayState, native};
use omapasswd_next_ui::i18n::{t, tf};
use omapasswd_next_ui::state::AppState;
use omapasswd_next_ui::store::{Intent, Link, Scope, Store};
use omapasswd_next_ui::window::{self, MainWindow, Services};

use crate::fatal;

/// Sem conexão depois disto, tenta iniciar o serviço local uma vez.
const SERVICE_WAIT: Duration = Duration::from_millis(1500);
/// Prazo do serviço para dizer que o painel de desbloqueio apareceu.
const UNLOCK_WAIT: Duration = Duration::from_secs(3);
/// No início da sessão: até o serviço responder, e até a barra ficar pronta.
const SETTINGS_WAIT: Duration = Duration::from_secs(8);
const BAR_WAIT: Duration = Duration::from_secs(30);

/// O que chega de fora do laço da interface.
enum Wake {
    Show,
    Tray(TrayAction),
}

struct Main {
    state: Entity<AppState>,
    services: Services,
    window: Option<AnyWindowHandle>,
    opening: bool,
    /// Outra janela tem o lugar e não responde: esta fica sem ícone.
    tray_allowed: bool,
    tray: Rc<RefCell<Option<Box<dyn TrayHandle>>>>,
    /// O que o ícone mostra agora.
    shown: Option<TrayState>,
    handed_over: u32,
    window_requests: u32,
    wake: async_channel::Sender<Wake>,
    _instance: native::DbusInstance,
}

type Shared = Rc<RefCell<Main>>;

fn wait_from(name: &str, default: Duration) -> Duration {
    std::env::var(name).ok().and_then(|ms| ms.parse().ok()).map_or(default, Duration::from_millis)
}

/// O serviço já disse de quem é o segundo plano e se há ícone.
fn wants_icon(store: &Store) -> Option<bool> {
    let owns = store.status.as_ref()?.owns_background == Some(true);
    Some(owns && store.setting("tray").as_bool()?)
}

fn tray_state(store: &Store) -> TrayState {
    let locked = !store.open();
    let toggle = if locked { (TrayAction::Unlock, "tray.unlock") } else { (TrayAction::Lock, "tray.lock") };
    let items = [
        (TrayAction::Open, "tray.open"),
        (TrayAction::Quick, "tray.quick"),
        toggle,
        (TrayAction::Sync, "tray.sync"),
        (TrayAction::Quit, "tray.quit"),
    ];
    TrayState {
        locked,
        title: t(if locked { "tray.locked" } else { "tray.unlocked" }).into(),
        items: items.into_iter().map(|(action, label)| (action, t(label).into())).collect(),
    }
}

/// `hidden`: o início com a sessão, só com o ícone.
pub fn run(hidden: bool, cx: &mut App) {
    let (wake, wakes) = async_channel::unbounded();
    let mut instance = native::DbusInstance::new();
    let show = wake.clone();
    let claim = instance.claim(Arc::new(move || {
        let _ = show.try_send(Wake::Show);
    }));
    if claim == Claim::Forwarded {
        // O laço da interface ainda não começou, e `cx.quit()` não teria efeito.
        std::process::exit(0);
    }
    let tray_allowed = claim == Claim::Primary;
    let hidden = hidden && tray_allowed;
    let shell: Arc<dyn Shell> = Arc::new(native::LinuxShell);
    let state = AppState::start(Scope::Window, Arc::new(native::UnixTransport::new()), cx);
    let tray: Rc<RefCell<Option<Box<dyn TrayHandle>>>> = Rc::default();
    let icon = tray.clone();
    let services = Services {
        shell: shell.clone(),
        prefs: Arc::new(native::FilePrefs::new()),
        autostart: Arc::new(native::XdgAutostart::new()),
        in_tray: Rc::new(move || icon.borrow().as_ref().is_some_and(|icon| icon.active())),
    };
    let main = Rc::new(RefCell::new(Main {
        state: state.clone(),
        services,
        window: None,
        opening: false,
        tray_allowed,
        tray,
        shown: None,
        handed_over: 0,
        window_requests: 0,
        wake,
        _instance: instance,
    }));
    // Até o ícone aparecer, a falta de janela não encerra o app.
    let starting = Rc::new(Cell::new(hidden));

    let (follower, busy) = (main.clone(), starting.clone());
    cx.observe(&state, move |_, cx| follow(&follower, busy.get(), cx)).detach();
    // Os textos do menu acompanham o idioma, que muda junto com o tema.
    let follower = main.clone();
    cx.observe_global::<Theme>(move |cx| refresh_icon(&follower, cx)).detach();

    let events = main.clone();
    cx.spawn(async move |cx| {
        while let Ok(event) = wakes.recv().await {
            cx.update(|cx| match event {
                Wake::Show => show_window(&events, cx),
                Wake::Tray(action) => on_tray(&events, action, cx),
            });
        }
    })
    .detach();

    let connecting = state.clone();
    cx.spawn(async move |cx| {
        cx.background_executor().timer(SERVICE_WAIT).await;
        if cx.update(|cx| connecting.read(cx).store.link != Link::Up) {
            shell.start_service();
        }
    })
    .detach();

    if hidden { wait_for_icon(main, starting, cx) } else { show_window(&main, cx) }
}

/// No início da sessão, o app só fica se houver um ícone para mostrar.
fn wait_for_icon(main: Shared, starting: Rc<Cell<bool>>, cx: &mut App) {
    let settings_wait = wait_from("OMAPASSWD_TRAY_SETTINGS_WAIT_MS", SETTINGS_WAIT);
    let bar_wait = wait_from("OMAPASSWD_TRAY_WAIT_MS", BAR_WAIT);
    cx.spawn(async move |cx| {
        let start = Instant::now();
        loop {
            let (wants, active, window) = cx.update(|cx| {
                let main = main.borrow();
                let wants = wants_icon(&main.state.read(cx).store);
                (wants, (main.services.in_tray)(), main.window.is_some() || main.opening)
            });
            if active || window {
                break; // com o ícone, ou o usuário já abriu a janela
            }
            match wants {
                // Com erro, o `omapasswd tray` abre o app atual no lugar.
                None if start.elapsed() > settings_wait => {
                    eprintln!("omapasswd-next: o serviço local não respondeu; sem ícone na bandeja");
                    std::process::exit(1);
                }
                Some(false) => {
                    eprintln!("omapasswd-next: o ícone está desligado ou é do outro app");
                    return cx.update(|cx| cx.quit());
                }
                Some(true) if start.elapsed() > bar_wait => {
                    eprintln!("omapasswd-next: esta sessão não tem uma bandeja");
                    return cx.update(|cx| cx.quit());
                }
                _ => cx.background_executor().timer(Duration::from_millis(100)).await,
            }
        }
        starting.set(false);
    })
    .detach();
}

/// Uma janela que o sistema ainda conhece.
fn open_window(main: &Shared, cx: &mut App) -> Option<AnyWindowHandle> {
    let window = main.borrow().window?;
    if cx.windows().contains(&window) {
        return Some(window);
    }
    main.borrow_mut().window = None;
    None
}

fn show_window(main: &Shared, cx: &mut App) {
    if let Some(window) = open_window(main, cx) {
        let _ = window.update(cx, |_, window, _| window.activate_window());
        return;
    }
    if std::mem::replace(&mut main.borrow_mut().opening, true) {
        return;
    }
    let (state, services) = {
        let main = main.borrow();
        (main.state.clone(), main.services.clone())
    };
    let points = |(w, h): (f32, f32)| size(px(w), px(h));
    let options = native::main_options(window::window_title(), points(window::SIZE), points(window::MIN_SIZE), cx);
    let opened = gpui_kit::open_window(options, cx, move |window, cx| {
        let view = cx.new(|cx| MainWindow::new(state, services, window, cx));
        let asked = view.clone();
        window.on_window_should_close(cx, move |_, cx| asked.update(cx, |view, cx| view.may_close(cx)));
        view
    });
    let main = main.clone();
    cx.spawn(async move |cx| match opened.await {
        Ok((window, _)) => {
            {
                let mut main = main.borrow_mut();
                main.window = Some(window);
                main.opening = false;
            }
            cx.update(|cx| {
                let _ = window.update(cx, |_, window, _| window.activate_window());
            });
        }
        Err(e) => fatal(&tf("fatal.graphics", &[("reason", &format!("{e:#}"))])),
    })
    .detach();
}

/// Põe o ícone, a janela e o processo de acordo com o estado.
fn follow(main: &Shared, starting: bool, cx: &mut App) {
    let state = main.borrow().state.clone();
    let store = &state.read(cx).store;
    if store.quitting {
        return quit(main, cx);
    }
    let (wants, handed_over, requests) = (wants_icon(store), store.handed_over, store.window_requests);
    if std::mem::replace(&mut main.borrow_mut().handed_over, handed_over) != handed_over {
        let shell = main.borrow().services.shell.clone();
        cx.background_spawn(async move {
            if let Err(e) = shell.start_background_app() {
                eprintln!("omapasswd-next: não consegui iniciar o app atual: {e}");
            }
        })
        .detach();
    }
    if std::mem::replace(&mut main.borrow_mut().window_requests, requests) != requests {
        show_window(main, cx);
    }
    // Sem resposta do serviço, o ícone fica como está.
    let allowed = main.borrow().tray_allowed;
    match wants.map(|wants| wants && allowed) {
        Some(true) => add_icon(main, cx),
        Some(false) if main.borrow().tray.borrow().is_some() => remove_icon(main, starting, cx),
        _ => {}
    }
    refresh_icon(main, cx);
}

fn add_icon(main: &Shared, cx: &mut App) {
    let (state, tray, wake) = {
        let main = main.borrow();
        (tray_state(&main.state.read(cx).store), main.tray.clone(), main.wake.clone())
    };
    if tray.borrow().is_some() {
        return;
    }
    let on_action = Arc::new(move |action| {
        let _ = wake.try_send(Wake::Tray(action));
    });
    match native::SniTray::new().show(state.clone(), on_action) {
        Ok(icon) => {
            *tray.borrow_mut() = Some(icon);
            main.borrow_mut().shown = Some(state);
        }
        Err(e) => {
            // Uma vez só: o estado muda muitas vezes.
            main.borrow_mut().tray_allowed = false;
            eprintln!("omapasswd-next: sem ícone na bandeja: {e}");
        }
    }
}

/// Sem ícone nem janela, não haveria como ver nem fechar o app.
fn remove_icon(main: &Shared, starting: bool, cx: &mut App) {
    let owns = main.borrow().state.read(cx).store.status.as_ref().is_some_and(|s| s.owns_background == Some(true));
    let has_window = open_window(main, cx).is_some() || main.borrow().opening;
    let icon = main.borrow().tray.borrow_mut().take();
    main.borrow_mut().shown = None;
    drop(icon);
    if has_window || starting {
        return;
    }
    // O ícone foi desligado: a janela volta. O outro app assumiu: este sai.
    if owns { show_window(main, cx) } else { cx.quit() }
}

fn refresh_icon(main: &Shared, cx: &mut App) {
    let state = tray_state(&main.borrow().state.read(cx).store);
    let tray = main.borrow().tray.clone();
    if let Some(icon) = &*tray.borrow()
        && main.borrow().shown.as_ref() != Some(&state)
    {
        icon.update(state.clone());
        main.borrow_mut().shown = Some(state);
    }
}

fn on_tray(main: &Shared, action: TrayAction, cx: &mut App) {
    let state = main.borrow().state.clone();
    let mut act = |change: fn(&mut Store) -> _| state.update(cx, |state, cx| state.act(cx, change));
    match action {
        TrayAction::Open => show_window(main, cx),
        TrayAction::Toggle => match open_window(main, cx) {
            Some(window) => {
                let _ = window.update(cx, |_, window, _| window.remove_window());
                main.borrow_mut().window = None;
            }
            None => show_window(main, cx),
        },
        TrayAction::Quick => {
            let shell = main.borrow().services.shell.clone();
            cx.background_spawn(async move {
                if let Err(e) = shell.open_quick() {
                    eprintln!("omapasswd-next: não consegui abrir o acesso rápido: {e}");
                }
            })
            .detach();
        }
        TrayAction::Lock => act(Store::lock),
        TrayAction::Sync => act(Store::sync_now),
        TrayAction::Unlock => {
            act(Store::show_unlock);
            cx.spawn(async move |cx| {
                cx.background_executor().timer(UNLOCK_WAIT).await;
                state.update(cx, |state, cx| {
                    state.act(cx, |store| {
                        store.unlock_not_shown();
                        Vec::new()
                    });
                });
            })
            .detach();
        }
        TrayAction::Quit => {
            act(|store| store.request(Intent::Quit));
            // Uma edição pela metade: a pergunta aparece na janela.
            if state.read(cx).store.pending.is_some() {
                show_window(main, cx);
            }
        }
    }
}

/// O ícone sai antes do processo, para a barra não guardar um que não responde.
fn quit(main: &Shared, cx: &mut App) {
    let icon = main.borrow().tray.borrow_mut().take();
    drop(icon);
    cx.quit();
}
