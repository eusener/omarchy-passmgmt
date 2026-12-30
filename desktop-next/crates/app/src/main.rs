//! `omapasswd-next`: o app portável. Por enquanto, os painéis: `--prompt <id>`
//! mostra um pedido do daemon, e `--quick`, o acesso rápido.

mod panel;

use std::sync::Arc;

use gpui_kit::QuitMode;
use omapasswd_next_platform::{Callback, Locale, Notifier, Prefs, SystemTheme, native};
use omapasswd_next_ui::i18n::{self, t};
use omapasswd_next_ui::icons::Assets;
use omapasswd_next_ui::store::Scope;
use omapasswd_next_ui::theme;

/// Sem janela para mostrar, o motivo vai ao terminal e a uma notificação.
fn fatal(reason: &str) -> ! {
    let body = format!("{reason}\n{}", t("fatal.advice"));
    eprintln!("omapasswd-next: {body}");
    if let Err(e) = native::DbusNotifier.notify(&t("fatal.title"), &body) {
        eprintln!("omapasswd-next: sem notificação: {e}");
    }
    std::process::exit(1);
}

fn scope(args: &[String]) -> Option<Scope> {
    match args {
        [quick] if quick == "--quick" => Some(Scope::Quick),
        [prompt, id] if prompt == "--prompt" && !id.is_empty() => Some(Scope::Prompt(id.clone())),
        _ => None,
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
    let Some(scope) = scope(&args) else {
        eprintln!("uso: omapasswd-next --quick | --prompt <id>");
        std::process::exit(2);
    };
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
        panel::run(scope, Arc::new(native::LinuxShell), cx);
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_arguments_choose_the_panel() {
        let parse = |args: &[&str]| scope(&args.iter().map(|a| a.to_string()).collect::<Vec<_>>());
        assert_eq!(parse(&["--quick"]), Some(Scope::Quick));
        assert_eq!(parse(&["--prompt", "abc"]), Some(Scope::Prompt("abc".into())));
        assert_eq!(parse(&["--prompt"]), None);
        assert_eq!(parse(&["--prompt", ""]), None);
        assert_eq!(parse(&[]), None);
    }
}
