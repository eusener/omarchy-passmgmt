//! O processo de um painel: abre a janela, a recria para recuperar o teclado e
//! encerra quando não há mais o que mostrar.

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

use gpui_kit::layer_shell::LayerShellNotSupportedError;
use gpui_kit::{AnyWindowHandle, App, AppContext, Entity, EventEmitter, Subscription, WeakEntity};
use omapasswd_next_platform::{Shell, Surface, native};
use omapasswd_next_ui::i18n::tf;
use omapasswd_next_ui::panel::{Look, PanelEvent};
use omapasswd_next_ui::prompt::{self, PromptPanel};
use omapasswd_next_ui::quick::{self, QuickPanel};
use omapasswd_next_ui::state::AppState;
use omapasswd_next_ui::store::{Link, Scope};
use omapasswd_next_ui::unlock::Draft;

use crate::fatal;

/// Quanto um painel espera pelos detalhes do pedido.
const PROMPT_WAIT: Duration = Duration::from_secs(10);
/// Sem conexão depois disto, tenta iniciar o serviço local uma vez.
const SERVICE_WAIT: Duration = Duration::from_millis(1500);
/// Prazo da última resposta ao daemon antes de encerrar.
const FAREWELL: Duration = Duration::from_secs(1);

struct Panel {
    state: Entity<AppState>,
    scope: Scope,
    shell: Arc<dyn Shell>,
    surface: Surface,
    animate: bool,
    window: Option<AnyWindowHandle>,
    prompt: Option<WeakEntity<PromptPanel>>,
    focus_requests: u32,
    subscriptions: Vec<Subscription>,
}

type Shared = Rc<RefCell<Panel>>;

pub fn run(scope: Scope, shell: Arc<dyn Shell>, cx: &mut App) {
    let state = AppState::start(scope.clone(), Arc::new(native::UnixTransport::new()), cx);
    let panel = Rc::new(RefCell::new(Panel {
        state: state.clone(),
        surface: shell.surface(),
        animate: shell.animations(),
        scope: scope.clone(),
        shell: shell.clone(),
        window: None,
        prompt: None,
        focus_requests: 0,
        subscriptions: Vec::new(),
    }));
    open(panel.clone(), Draft::default(), cx);

    let watcher = cx.observe(&state, {
        let panel = panel.clone();
        move |state, cx| {
            let requests = state.read(cx).store.focus_requests;
            if std::mem::replace(&mut panel.borrow_mut().focus_requests, requests) != requests {
                refocus(panel.clone(), cx);
            }
        }
    });
    panel.borrow_mut().subscriptions.push(watcher);

    cx.spawn(async move |cx| {
        cx.background_executor().timer(SERVICE_WAIT).await;
        if cx.update(|cx| state.read(cx).store.link != Link::Up) {
            shell.start_service();
        }
        if matches!(scope, Scope::Prompt(_)) {
            cx.background_executor().timer(PROMPT_WAIT - SERVICE_WAIT).await;
            // Sem o pedido em mãos, não há o que mostrar nem por que continuar.
            cx.update(|cx| {
                if state.read(cx).store.prompt.is_none() {
                    cx.quit();
                }
            });
        }
    })
    .detach();
}

/// O Hyprland só dá o teclado a uma superfície quando ela aparece: a janela é
/// aberta de novo, com o que já foi digitado.
fn refocus(panel: Shared, cx: &mut App) {
    let (window, prompt) = {
        let p = panel.borrow();
        (p.window, p.prompt.as_ref().and_then(WeakEntity::upgrade))
    };
    let (Some(window), Some(prompt)) = (window, prompt) else { return };
    if window.update(cx, |_, window, _| window.is_window_active()).unwrap_or(false) {
        return;
    }
    if panel.borrow().surface == Surface::Modal {
        let _ = window.update(cx, |_, window, _| window.activate_window());
        return;
    }
    panel.borrow_mut().animate = false;
    let draft = prompt.read(cx).draft(cx);
    open(panel, draft, cx);
}

fn open(panel: Shared, draft: Draft, cx: &mut App) {
    let (scope, state, surface, animate) = {
        let p = panel.borrow();
        (p.scope.clone(), p.state.clone(), p.surface, p.animate)
    };
    let look = match (surface, animate) {
        (Surface::Modal, _) => Look::Modal,
        (Surface::Panel, true) => Look::Drop,
        (Surface::Panel, false) => Look::Still,
    };
    let (app_id, size) = match &scope {
        Scope::Quick => ("omapasswd-next-quick", quick::surface()),
        _ => ("omapasswd-next", prompt::surface()),
    };
    let options = match surface {
        Surface::Panel => native::panel_options(app_id, size),
        Surface::Modal => native::modal_options(app_id, size, cx),
    };
    // Sem `gpui_kit::open_window`: o Root da biblioteca desenha em toda superfície
    // layer-shell uma moldura quadrada com sombra, em volta do cartão.
    //
    // A tela é ouvida já ao nascer: no modal, o primeiro quadro pode sair antes de
    // `open_window` terminar, e sem o aviso dele o pedido nunca seria buscado.
    let events = panel.clone();
    cx.spawn(async move |cx| {
        let opened: Result<(), _> = match scope {
            Scope::Quick => {
                let task = cx.update(|cx| {
                    cx.open_window(options, move |window, cx| {
                        let view = cx.new(|cx| QuickPanel::new(state, look, window, cx));
                        listen(&events, &view, cx);
                        view
                    })
                });
                task.await.map(|window| cx.update(|cx| replace(&panel, window.into(), None, cx)))
            }
            _ => {
                let mut draft = Some(draft);
                let task = cx.update(|cx| {
                    cx.open_window(options, move |window, cx| {
                        let draft = draft.take().unwrap_or_default();
                        let view = cx.new(|cx| PromptPanel::new(state, look, draft, window, cx));
                        listen(&events, &view, cx);
                        view
                    })
                });
                task.await.map(|window| {
                    cx.update(|cx| {
                        let view = window.entity(cx).ok().map(|view| view.downgrade());
                        replace(&panel, window.into(), view, cx);
                    });
                })
            }
        };
        match opened {
            Ok(()) if surface == Surface::Modal => cx.update(|cx| {
                let window = panel.borrow().window;
                if let Some(window) = window {
                    let _ = window.update(cx, |_, window, _| {
                        native::keep_above(window);
                        window.activate_window();
                    });
                }
            }),
            Ok(()) => {}
            Err(e) if surface == Surface::Panel && e.is::<LayerShellNotSupportedError>() => {
                panel.borrow_mut().surface = Surface::Modal;
                cx.update(|cx| open(panel, Draft::default(), cx));
            }
            Err(e) => fatal(&tf("fatal.graphics", &[("reason", &format!("{e:#}"))])),
        }
    })
    .detach();
}

fn listen<V: EventEmitter<PanelEvent>>(panel: &Shared, view: &Entity<V>, cx: &mut App) {
    let events = panel.clone();
    let subscription = cx.subscribe(view, move |_, event, cx| on_event(&events, event, cx));
    panel.borrow_mut().subscriptions.push(subscription);
}

/// A janela nova existe antes de a velha sair.
fn replace(panel: &Shared, window: AnyWindowHandle, prompt: Option<WeakEntity<PromptPanel>>, cx: &mut App) {
    let old = {
        let mut p = panel.borrow_mut();
        p.prompt = prompt;
        p.window.replace(window)
    };
    if let Some(old) = old {
        let _ = old.update(cx, |_, window, _| window.remove_window());
    }
}

fn on_event(panel: &Shared, event: &PanelEvent, cx: &mut App) {
    let state = panel.borrow().state.clone();
    match event {
        PanelEvent::Drawn => state.update(cx, |state, cx| state.act(cx, |store| store.drawn())),
        PanelEvent::OpenCurrentApp => {
            if let Err(e) = panel.borrow().shell.open_current_app() {
                eprintln!("omapasswd-next: não consegui abrir o app atual: {e}");
            }
        }
        PanelEvent::Closed => {
            let window = panel.borrow_mut().window.take();
            if let Some(window) = window {
                let _ = window.update(cx, |_, window, _| window.remove_window());
            }
            cx.spawn(async move |cx| {
                let step = Duration::from_millis(10);
                let mut waited = Duration::ZERO;
                while waited < FAREWELL && cx.update(|cx| state.read(cx).store.answering()) {
                    cx.background_executor().timer(step).await;
                    waited += step;
                }
                cx.update(|cx| cx.quit());
            })
            .detach();
        }
    }
}
