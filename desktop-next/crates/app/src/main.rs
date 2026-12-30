//! Ainda o protótipo: `omapasswd-next --prompt demo` abre o painel
//! sem falar com o daemon e escreve cada evento no stderr, com o tempo desde o
//! início do processo.

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use gpui_kit::{AnyWindowHandle, App, AppContext, QuitMode, layer_shell::LayerShellNotSupportedError};
use omapasswd_next_platform::{Callback, Locale, Notifier, Prefs, Shell, Surface, SystemTheme, native};
use omapasswd_next_ui::i18n::{self, t, tf};
use omapasswd_next_ui::icons::Assets;
use omapasswd_next_ui::prompt::{Look, PromptEvent, PromptPanel, SURFACE};
use omapasswd_next_ui::theme;

struct Demo {
    start: Instant,
    typed: String,
    window: Option<AnyWindowHandle>,
}

type Shared = Rc<RefCell<Demo>>;

fn log(demo: &Shared, text: &str) {
    eprintln!("{} {text}", demo.borrow().start.elapsed().as_millis());
}

fn open(demo: Shared, panel: bool, animate: bool, cx: &mut App) {
    let options = if panel { native::panel_options(SURFACE) } else { native::modal_options(SURFACE) };
    let look = match (panel, animate) {
        (false, _) => Look::Modal,
        (true, true) => Look::Drop,
        (true, false) => Look::Still,
    };
    let typed = demo.borrow().typed.clone();
    // Sem `gpui_kit::open_window`: o Root da biblioteca desenha em toda superfície
    // layer-shell uma moldura quadrada com sombra, em volta do cartão.
    let task = cx.open_window(options, move |window, cx| cx.new(|cx| PromptPanel::new(typed, look, window, cx)));
    cx.spawn(async move |cx| match task.await {
        Ok(window) => cx.update(|cx| {
            let handle = window.into();
            let Ok(view) = window.entity(cx) else { return };
            // A janela nova existe antes de a velha sair.
            let old = demo.borrow_mut().window.replace(handle);
            if let Some(old) = old {
                let _ = old.update(cx, |_, window, _| window.remove_window());
            }
            log(&demo, if panel { "open panel" } else { "open modal" });
            cx.subscribe(&view, move |_, event, cx| match event {
                PromptEvent::Drawn => log(&demo, "drawn"),
                PromptEvent::Active(on) => log(&demo, &format!("active {on}")),
                PromptEvent::Typed(text) => {
                    demo.borrow_mut().typed = text.clone();
                    log(&demo, &format!("typed {text}"));
                }
                PromptEvent::Submitted(text) => {
                    log(&demo, &format!("submitted {text}"));
                    cx.quit();
                }
                PromptEvent::Denied => {
                    log(&demo, "denied");
                    cx.quit();
                }
            })
            .detach();
        }),
        Err(e) if panel && e.is::<LayerShellNotSupportedError>() => {
            log(&demo, "no layer shell");
            cx.update(|cx| open(demo, false, animate, cx));
        }
        Err(e) => {
            fatal(&tf("fatal.graphics", &[("reason", &format!("{e:#}"))]));
        }
    })
    .detach();
}

/// Sem janela para mostrar, o motivo vai ao terminal e a uma notificação.
fn fatal(reason: &str) -> ! {
    let body = format!("{reason}\n{}", t("fatal.advice"));
    eprintln!("omapasswd-next: {body}");
    if let Err(e) = native::DbusNotifier.notify(&t("fatal.title"), &body) {
        eprintln!("omapasswd-next: sem notificação: {e}");
    }
    std::process::exit(1);
}

fn main() {
    let start = Instant::now();
    // Antes da proteção, que faz o portal recusar o processo.
    let system = native::PortalTheme::read();
    let failed = native::harden();
    if !failed.is_empty() {
        eprintln!("omapasswd-next: proteções de memória indisponíveis: {}", failed.join(", "));
    }
    i18n::set_language(&native::OmarchyLocale::new().language());
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args != ["--prompt", "demo"] {
        eprintln!("uso: omapasswd-next --prompt demo");
        std::process::exit(2);
    }
    if !native::has_display() {
        fatal(&t("fatal.no_session"));
    }
    let shell = native::LinuxShell;
    let panel = shell.surface() == Surface::Panel;
    let animate = shell.animations();
    let refocus = native::refocus_signal();
    gpui_kit::application().with_assets(Assets).with_quit_mode(QuitMode::Explicit).run(move |cx| {
        gpui_kit::init(cx);
        let prefs = native::FilePrefs::new();
        theme::init(prefs.theme(), system.dark(), cx);
        // Mudou no sistema, ou noutro processo do app.
        let changed = Arc::new(AtomicBool::new(false));
        let flag = changed.clone();
        let on_change: Callback = Arc::new(move || flag.store(true, Ordering::SeqCst));
        let watches = (prefs.watch(on_change.clone()), system.watch(on_change));
        let demo: Shared = Rc::new(RefCell::new(Demo { start, typed: String::new(), window: None }));
        open(demo.clone(), panel, animate, cx);
        cx.spawn(async move |cx| {
            let _watches = watches;
            loop {
                cx.background_executor().timer(Duration::from_millis(30)).await;
                if changed.swap(false, Ordering::SeqCst) {
                    cx.update(|cx| theme::apply(prefs.theme(), system.dark(), cx));
                }
                if native::take(&refocus) {
                    log(&demo, "refocus");
                    let demo = demo.clone();
                    cx.update(|cx| open(demo, panel, false, cx));
                }
            }
        })
        .detach();
    });
}
