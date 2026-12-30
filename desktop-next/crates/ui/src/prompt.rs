//! O painel de um pedido: destravar o cofre, aprovar um terminal ou uma
//! assinatura SSH.

use std::time::Duration;

use gpui_kit::component::Disableable;
use gpui_kit::component::button::{Button, ButtonVariants};
use gpui_kit::prelude::*;
use gpui_kit::{
    Context, Entity, EventEmitter, FocusHandle, KeyDownEvent, Pixels, SharedString, Size, Subscription, Window, div, px,
};
use serde_json::Value;

use crate::i18n::{t, tf};
use crate::panel::{self, Chrome, Look, PanelEvent};
use crate::state::AppState;
use crate::store::Prompt;
use crate::unlock::{Draft, UnlockEvent, UnlockForm};

pub const WIDTH: Pixels = px(460.);
/// Antes de saber o pedido; depois, a altura acompanha o cartão.
pub fn surface() -> Size<Pixels> {
    panel::surface(WIDTH, px(180.))
}

/// O painel surge onde o ponteiro pode estar, e com o teclado: aprovar só vale
/// depois deste tempo à vista. Negar vale desde o início.
pub const ARM_AFTER: Duration = Duration::from_millis(500);

pub struct PromptPanel {
    state: Entity<AppState>,
    chrome: Chrome,
    focus: FocusHandle,
    form: Option<Entity<UnlockForm>>,
    /// Texto da janela anterior, até o formulário existir.
    draft: Option<Draft>,
    /// Os botões que aprovam já valem. `None` antes de o pedido aparecer.
    armed: Option<bool>,
    drawn: bool,
    _subscriptions: Vec<Subscription>,
}

impl EventEmitter<PanelEvent> for PromptPanel {}

fn text<'a>(details: &'a Value, key: &str) -> &'a str {
    details[key].as_str().unwrap_or_default()
}

/// Ícone, título e explicação de um pedido.
fn describe(prompt: &Prompt, no_account: bool) -> (&'static str, SharedString, Option<SharedString>) {
    let d = &prompt.details;
    let or = |key, fallback| if text(d, key).is_empty() { t(fallback) } else { text(d, key).to_owned().into() };
    match prompt.kind.as_str() {
        "unlock" if no_account => ("user", t("prompt.no_account"), Some(t("prompt.no_account_body"))),
        "unlock" => {
            let title = match text(d, "requested_by") {
                "gui" => return ("lock", t("unlock.locked"), None),
                "native-host" => t("prompt.unlock_extension"),
                "cli" => t("prompt.unlock_terminal"),
                "ssh" => t("prompt.unlock_ssh"),
                _ => t("prompt.unlock_program"),
            };
            ("lock", title, Some(t("prompt.unlock_body")))
        }
        "cli.approve" => {
            let title = tf("prompt.terminal", &[("terminal", text(d, "terminal"))]);
            ("terminal", title, Some(t("prompt.terminal_body")))
        }
        "ssh.sign" => {
            let host = or("host", "prompt.unknown_host");
            let process = or("process", "prompt.local_program");
            let body = if d["forwarded"] == true {
                let via = or("via", "prompt.another_machine");
                tf("prompt.ssh_forwarded", &[("via", &via), ("host", &host)])
            } else if text(d, "namespace") == "git" {
                tf("prompt.ssh_git", &[("process", &process)])
            } else if !text(d, "namespace").is_empty() {
                tf("prompt.ssh_data", &[("namespace", text(d, "namespace")), ("process", &process)])
            } else {
                let pid = d["pid"].as_i64().map_or_else(|| "?".to_owned(), |pid| pid.to_string());
                tf("prompt.ssh_host", &[("host", &host), ("process", &process), ("pid", &pid)])
            };
            ("key-round", tf("prompt.ssh", &[("key", text(d, "key"))]), Some(body))
        }
        _ => ("shield", t("prompt.unknown"), None),
    }
}

impl PromptPanel {
    pub fn new(state: Entity<AppState>, look: Look, draft: Draft, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let focus = cx.focus_handle();
        // Sem botão escolhido: o foco fica no painel, que só entende Esc e Tab.
        focus.focus(window, cx);
        let subscriptions = vec![cx.observe_in(&state, window, |this, _, window, cx| this.on_state(window, cx))];
        let mut this = Self {
            state,
            chrome: Chrome::new(look, surface().width),
            focus,
            form: None,
            draft: Some(draft),
            armed: None,
            drawn: false,
            _subscriptions: subscriptions,
        };
        this.on_state(window, cx);
        this
    }

    /// O que foi digitado, para a janela que vai substituir esta.
    pub fn draft(&self, cx: &gpui_kit::App) -> Draft {
        self.form.as_ref().map(|form| form.read(cx).draft(cx)).unwrap_or_default()
    }

    fn on_state(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let store = &self.state.read(cx).store;
        if store.finished {
            self.leave(cx);
        } else if let Some(prompt) = &store.prompt {
            let wants_form = prompt.kind == "unlock" && !store.no_account();
            let own = text(&prompt.details, "requested_by") == "gui";
            if !wants_form {
                // O campo que sai leva o foco junto, e sem ele o Esc não chega aqui.
                if self.form.take().is_some() {
                    self.focus.focus(window, cx);
                }
            } else if self.form.is_none() {
                let deny = t(if own { "prompt.cancel" } else { "prompt.deny" });
                let (state, draft) = (self.state.clone(), self.draft.take().unwrap_or_default());
                let form = cx.new(|cx| UnlockForm::new(state, Some(deny), draft, window, cx));
                let denied = cx.subscribe(&form, |this, _, _: &UnlockEvent, cx| this.answer(false, false, cx));
                self._subscriptions.push(denied);
                self.form = Some(form);
            }
        }
        cx.notify();
    }

    fn leave(&mut self, cx: &mut Context<Self>) {
        if std::mem::replace(&mut self.chrome.leaving, true) {
            return;
        }
        let exit = if self.state.read(cx).store.prompt.is_some() { self.chrome.exit_time() } else { Duration::ZERO };
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(exit).await;
            let _ = this.update(cx, |_, cx| cx.emit(PanelEvent::Closed));
        })
        .detach();
    }

    fn answer(&mut self, approved: bool, remember: bool, cx: &mut Context<Self>) {
        self.state.update(cx, |state, cx| state.act(cx, |store| store.answer(approved, remember)));
    }

    /// Conta o tempo à vista a partir do primeiro quadro com o pedido.
    fn arm(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.armed.is_some() {
            return;
        }
        self.armed = Some(false);
        panel::after_frame(window, cx, |_, _, cx| {
            cx.spawn(async move |this, cx| {
                cx.background_executor().timer(ARM_AFTER).await;
                let _ = this.update(cx, |this, cx| {
                    this.armed = Some(true);
                    cx.notify();
                });
            })
            .detach();
        });
    }

    fn approval_buttons(&self, prompt: &Prompt, cx: &mut Context<Self>) -> gpui_kit::Div {
        let ssh = prompt.kind == "ssh.sign";
        let waiting = self.armed != Some(true);
        div()
            .flex()
            .flex_wrap()
            .justify_end()
            .gap_2()
            .child(
                Button::new("prompt-deny")
                    .ghost()
                    .label(t("prompt.deny"))
                    .on_click(cx.listener(|this, _, _, cx| this.answer(false, false, cx))),
            )
            .when(ssh && prompt.details["can_remember"] == true, |row| {
                row.child(
                    Button::new("prompt-remember")
                        .outline()
                        .label(t("prompt.allow_until_lock"))
                        .disabled(waiting)
                        .on_click(cx.listener(|this, _, _, cx| this.answer(true, true, cx))),
                )
            })
            .child(
                Button::new("prompt-allow")
                    .primary()
                    .label(t(if ssh { "prompt.allow_once" } else { "prompt.allow" }))
                    .disabled(waiting)
                    .on_click(cx.listener(|this, _, _, cx| this.answer(true, false, cx))),
            )
    }

    fn no_account_buttons(&self, cx: &mut Context<Self>) -> gpui_kit::Div {
        div()
            .flex()
            .justify_end()
            .gap_2()
            .child(
                Button::new("prompt-deny")
                    .ghost()
                    .label(t("prompt.cancel"))
                    .on_click(cx.listener(|this, _, _, cx| this.answer(false, false, cx))),
            )
            .child(Button::new("prompt-open-app").primary().label(t("app.open_current")).on_click(cx.listener(
                |this, _, _, cx| {
                    cx.emit(PanelEvent::OpenCurrentApp);
                    this.answer(false, false, cx);
                },
            )))
    }
}

impl Render for PromptPanel {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if !std::mem::replace(&mut self.drawn, true) {
            panel::after_frame(window, cx, |_, _, cx| cx.emit(PanelEvent::Drawn));
        }
        let body =
            div().track_focus(&self.focus).capture_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                if event.keystroke.key == "escape" {
                    this.answer(false, false, cx);
                }
                panel::cycle_focus(event, window, cx);
            }));
        let store = &self.state.read(cx).store;
        let no_account = store.no_account();
        // Sem o pedido, nada aparece: ele pode já ter sido retirado.
        let Some(prompt) = store.prompt.clone() else { return body.size_full().into_any_element() };
        self.arm(window, cx);
        let (icon, title, text) = describe(&prompt, no_account);
        let card = panel::card("prompt-card", title.clone(), cx)
            .p_5()
            .gap_3p5()
            .child(panel::header(icon, title, text, cx))
            .map(|card| match &self.form {
                Some(form) => card.child(form.clone()),
                None if prompt.kind == "unlock" => card.child(self.no_account_buttons(cx)),
                None => card.child(self.approval_buttons(&prompt, cx)),
            });
        self.chrome.place(body, card, cx)
    }
}
