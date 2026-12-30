//! `omapasswd-next`: o app portável. Sem argumentos, a janela principal; `--tray`
//! é o início com a sessão, só com o ícone; `--prompt <id>` mostra um pedido do
//! daemon, e `--quick`, o acesso rápido. `--use-current` devolve o segundo plano
//! ao app atual, sem janela.

mod panel;
mod window;

use std::sync::Arc;
use std::time::Duration;

use gpui_kit::QuitMode;
use omapasswd_next_platform::{Callback, Locale, Notifier, Prefs, Shell, SystemTheme, native};
use omapasswd_next_ui::i18n::{self, t, tf};
use omapasswd_next_ui::icons::Assets;
use omapasswd_next_ui::ipc;
use omapasswd_next_ui::store::Scope;
use omapasswd_next_ui::theme;

/// Prazo do serviço local para gravar a escolha.
const ANSWER_WAIT: Duration = Duration::from_secs(10);

/// Sem janela para mostrar, o motivo vai ao terminal e a uma notificação.
fn fatal(reason: &str) -> ! {
    let body = format!("{reason}\n{}", t("fatal.advice"));
    eprintln!("omapasswd-next: {body}");
    if let Err(e) = native::DbusNotifier.notify(&t("fatal.title"), &body) {
        eprintln!("omapasswd-next: sem notificação: {e}");
    }
    std::process::exit(1);
}

#[derive(Debug, PartialEq)]
enum Mode {
    Window { hidden: bool },
    Panel(Scope),
    UseCurrent,
}

fn mode(args: &[String]) -> Option<Mode> {
    match args {
        [] => Some(Mode::Window { hidden: false }),
        [tray] if tray == "--tray" => Some(Mode::Window { hidden: true }),
        [back] if back == "--use-current" => Some(Mode::UseCurrent),
        [quick] if quick == "--quick" => Some(Mode::Panel(Scope::Quick)),
        [prompt, id] if prompt == "--prompt" && !id.is_empty() => Some(Mode::Panel(Scope::Prompt(id.clone()))),
        _ => None,
    }
}

/// Grava a escolha e põe o app atual na bandeja.
fn use_current() -> ! {
    // Um serviço preso não prende o comando.
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || tx.send(ipc::use_current_app(&native::UnixTransport::new())));
    let done = rx.recv_timeout(ANSWER_WAIT).unwrap_or_else(|e| Err(e.to_string()));
    match done.and_then(|()| native::LinuxShell.start_background_app()) {
        Ok(()) => {
            println!("{}", t("current.set"));
            std::process::exit(0);
        }
        Err(reason) => {
            eprintln!("omapasswd-next: {}", tf("current.not_set", &[("reason", &reason)]));
            std::process::exit(1);
        }
    }
}

fn main() {
    // Antes da proteção, que faz o portal recusar o processo.
    let system = native::PortalTheme::read();
    let failed = native::harden();
    if !failed.is_empty() {
        eprintln!("omapasswd-next: proteções de memória indisponíveis: {}", failed.join(", "));
    }
    let locale = native::OmarchyLocale::new();
    i18n::set_language(&locale.language());
    let args: Vec<String> = std::env::args().skip(1).collect();
    let Some(mode) = mode(&args) else {
        eprintln!("uso: omapasswd-next [--tray | --quick | --prompt <id> | --use-current]");
        std::process::exit(2);
    };
    if mode == Mode::UseCurrent {
        use_current();
    }
    if !native::has_display() {
        fatal(&t("fatal.no_session"));
    }
    gpui_kit::application().with_assets(Assets).with_quit_mode(QuitMode::Explicit).run(move |cx| {
        gpui_kit::init(cx);
        let prefs = native::FilePrefs::new();
        theme::init(prefs.theme(), system.dark(), cx);
        // O tema mudou no sistema ou noutro processo do app, ou o idioma mudou.
        let (changed, changes) = async_channel::unbounded();
        let on_change: Callback = Arc::new(move || {
            let _ = changed.try_send(());
        });
        let watches = (prefs.watch(on_change.clone()), system.watch(on_change.clone()), locale.watch(on_change));
        cx.spawn(async move |cx| {
            let _watches = watches;
            while changes.recv().await.is_ok() {
                i18n::set_language(&locale.language());
                cx.update(|cx| theme::apply(prefs.theme(), system.dark(), cx));
            }
        })
        .detach();
        match mode {
            Mode::Window { hidden } => window::run(hidden, cx),
            Mode::Panel(scope) => panel::run(scope, Arc::new(native::LinuxShell), cx),
            Mode::UseCurrent => unreachable!("tratado antes de abrir a interface"),
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_arguments_choose_what_opens() {
        let parse = |args: &[&str]| mode(&args.iter().map(|a| a.to_string()).collect::<Vec<_>>());
        assert_eq!(parse(&[]), Some(Mode::Window { hidden: false }));
        assert_eq!(parse(&["--tray"]), Some(Mode::Window { hidden: true }));
        assert_eq!(parse(&["--use-current"]), Some(Mode::UseCurrent));
        assert_eq!(parse(&["--quick"]), Some(Mode::Panel(Scope::Quick)));
        assert_eq!(parse(&["--prompt", "abc"]), Some(Mode::Panel(Scope::Prompt("abc".into()))));
        assert_eq!(parse(&["--prompt"]), None);
        assert_eq!(parse(&["--prompt", ""]), None);
        assert_eq!(parse(&["--outro"]), None);
    }
}
