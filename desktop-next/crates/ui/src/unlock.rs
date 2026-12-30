//! O formulário de destravar, igual no painel de um pedido, no acesso rápido e
//! na janela: senha mestra e, quando há, chave de segurança e desbloqueio rápido.

use gpui_kit::component::button::{Button, ButtonVariants};
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::component::{ActiveTheme, Disableable, Icon};
use gpui_kit::prelude::*;
use gpui_kit::{App, Context, Entity, EventEmitter, FontWeight, SharedString, Subscription, Window, div, px};
use omapasswd_proto::ipc::{RpcError, codes};
use zeroize::Zeroizing;

use crate::i18n::{portuguese, t, tf, tn};
use crate::icons;
use crate::panel::notice;
use crate::state::AppState;
use crate::store::{Method, SecurityKey, Status};

pub enum UnlockEvent {
    Denied,
}

/// O que foi digitado, para a janela recriada continuar de onde estava.
#[derive(Default)]
pub struct Draft {
    pub password: Zeroizing<String>,
    pub pin: Zeroizing<String>,
    pub key_open: bool,
}

pub struct UnlockForm {
    state: Entity<AppState>,
    password: Entity<InputState>,
    pin: Entity<InputState>,
    key_open: bool,
    /// O botão que recusa o pedido, ao lado do Destravar.
    deny: Option<SharedString>,
    /// Na janela: botões de largura inteira e os outros métodos lado a lado.
    wide: bool,
    was_unlocking: Option<Method>,
    _subscriptions: Vec<Subscription>,
}

impl EventEmitter<UnlockEvent> for UnlockForm {}

impl UnlockForm {
    pub fn new(
        state: Entity<AppState>,
        deny: Option<SharedString>,
        draft: Draft,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let mut secret = |text: &str| {
            let input = cx.new(|cx| InputState::new(window, cx).masked(true));
            // `insert`, e não `default_value`, que deixa o cursor no começo.
            input.update(cx, |input, cx| input.insert(text.to_owned(), window, cx));
            input
        };
        let (password, pin) = (secret(&draft.password), secret(&draft.pin));
        let subscriptions = vec![
            cx.subscribe_in(&password, window, |this, _, event: &InputEvent, window, cx| {
                this.on_input(event, Method::Password, window, cx);
            }),
            cx.subscribe_in(&pin, window, |this, _, event: &InputEvent, window, cx| {
                this.on_input(event, Method::Key, window, cx);
            }),
            cx.observe_in(&state, window, Self::on_state),
        ];
        let was_unlocking = state.read(cx).store.unlocking;
        let form = Self {
            state,
            password,
            pin,
            key_open: draft.key_open,
            deny,
            wide: false,
            was_unlocking,
            _subscriptions: subscriptions,
        };
        form.focus(window, cx);
        form
    }

    pub fn wide(mut self) -> Self {
        self.wide = true;
        self
    }

    pub fn focus(&self, window: &mut Window, cx: &mut Context<Self>) {
        let input = if self.key_open { &self.pin } else { &self.password };
        input.update(cx, |input, cx| input.focus(window, cx));
    }

    pub fn draft(&self, cx: &App) -> Draft {
        let text = |input: &Entity<InputState>| Zeroizing::new(input.read(cx).value().to_string());
        Draft { password: text(&self.password), pin: text(&self.pin), key_open: self.key_open }
    }

    fn on_input(&mut self, event: &InputEvent, method: Method, window: &mut Window, cx: &mut Context<Self>) {
        match event {
            InputEvent::Change => {
                self.state.update(cx, |state, cx| {
                    if state.store.unlocking.is_none() && state.store.unlock_error.take().is_some() {
                        cx.notify();
                    }
                });
                cx.notify();
            }
            InputEvent::PressEnter { .. } => self.submit(method, window, cx),
            _ => {}
        }
    }

    /// Depois de um erro, o teclado volta ao campo que falhou.
    fn on_state(&mut self, state: Entity<AppState>, window: &mut Window, cx: &mut Context<Self>) {
        let store = &state.read(cx).store;
        let failed = store.unlock_error.as_ref().map(|(method, _)| *method);
        if self.was_unlocking.is_some() && store.unlocking.is_none() && failed.is_some() {
            self.key_open &= failed != Some(Method::Password);
            self.focus(window, cx);
        }
        self.was_unlocking = state.read(cx).store.unlocking;
        cx.notify();
    }

    fn submit(&mut self, method: Method, window: &mut Window, cx: &mut Context<Self>) {
        let input = match method {
            Method::Password => Some(&self.password),
            Method::Key => Some(&self.pin),
            Method::Quick => None,
        };
        let secret = input.map(|input| input.read(cx).value().to_string()).unwrap_or_default();
        if self.state.read(cx).store.unlocking.is_some() || (method == Method::Password && secret.is_empty()) {
            return;
        }
        // O campo é esvaziado no envio, dê certo ou não.
        if let Some(input) = input {
            input.clone().update(cx, |input, cx| input.set_value("", window, cx));
        }
        self.state.update(cx, |state, cx| state.act(cx, |store| store.unlock(method, secret)));
    }

    fn key_section(&self, key: SecurityKey, busy: Option<Method>, cx: &mut Context<Self>) -> gpui_kit::Div {
        let warning = if key.password_required {
            Some(t("unlock.key_password_required"))
        } else if !key.library {
            Some(t("unlock.key_library"))
        } else if !key.connected {
            Some(t("unlock.key_connect"))
        } else {
            None
        };
        let section = div()
            .flex()
            .flex_col()
            .gap_2()
            .children(warning.map(|text| notice("unlock-key-notice", text, cx.theme().warning)));
        if key.password_required {
            return section;
        }
        if !self.key_open {
            return section.child(
                Button::new("unlock-show-key")
                    .outline()
                    .icon(Icon::empty().path(icons::path("key-round")))
                    .label(t(if self.wide { "unlock.short_key" } else { "unlock.use_key" }))
                    .accessibility_label(t("unlock.use_key"))
                    .disabled(busy.is_some() || !key.library)
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.key_open = true;
                        this.focus(window, cx);
                        cx.notify();
                    })),
            );
        }
        let touching = busy == Some(Method::Key);
        section
            .child(Input::new(&self.pin).id("unlock-pin").aria_label(t("unlock.key_pin")).disabled(busy.is_some()))
            .child(
                Button::new("unlock-key")
                    .outline()
                    .icon(Icon::empty().path(icons::path("key-round")))
                    .label(t(if touching { "unlock.key_touch" } else { "unlock.with_key" }))
                    .disabled(busy.is_some() || !key.library)
                    .on_click(cx.listener(|this, _, window, cx| this.submit(Method::Key, window, cx))),
            )
    }
}

/// O motivo da falha, no idioma do app. O serviço só fala português.
pub fn error_text(method: Method, error: &RpcError) -> SharedString {
    let seconds =
        error.message.split(|c: char| !c.is_ascii_digit()).find(|s| !s.is_empty()).and_then(|s| s.parse().ok());
    match (error.code, method) {
        (codes::UNLOCK_FAILED, Method::Password) => match seconds {
            Some(seconds) => tn("unlock.wait", seconds),
            None => t("unlock.wrong_password"),
        },
        (codes::DENIED, _) => t("unlock.system_denied"),
        (codes::UNLOCK_FAILED, Method::Quick) => t("unlock.quick_expired"),
        (codes::UNLOCK_FAILED, Method::Key) => t("unlock.key_removed"),
        (codes::PASSWORD_REQUIRED, _) => t("unlock.key_password_required"),
        (codes::SECURITY_KEY, _) if !portuguese() => t("unlock.key_failed"),
        (codes::SECURITY_KEY, _) => error.message.clone().into(),
        _ => tf("unlock.failed", &[("reason", &error.message)]),
    }
}

impl Render for UnlockForm {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let store = &self.state.read(cx).store;
        let busy = store.unlocking;
        let error = store.unlock_error.as_ref().map(|(method, error)| error_text(*method, error));
        let status: Option<Status> = store.status.clone();
        let empty = self.password.read(cx).value().is_empty();
        let key = status.as_ref().and_then(|s| s.security_key);
        let quick = status.as_ref().is_some_and(|s| s.quick_unlock);
        let wide = self.wide;
        let fingerprint = status.as_ref().is_some_and(|s| s.fingerprint);
        // A digital está pronta, mas a senha mestra ainda não foi usada nesta sessão.
        let hint = status
            .as_ref()
            .filter(|s| s.fingerprint && !s.quick_unlock)
            .map(|s| t(if s.quick_unlock_enabled { "unlock.fingerprint_after" } else { "unlock.fingerprint_off" }));

        let others = key.is_some() || quick || hint.is_some();
        div()
            .flex()
            .flex_col()
            .gap_3p5()
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_1p5()
                    .child(div().font_weight(FontWeight::MEDIUM).child(t("unlock.password")))
                    .child(
                        Input::new(&self.password)
                            .id("unlock-password")
                            .aria_label(t("unlock.password"))
                            .disabled(busy.is_some()),
                    )
                    .children(error.map(|text| notice("unlock-error", text, cx.theme().danger))),
            )
            .child(
                div()
                    .flex()
                    .justify_end()
                    .gap_2()
                    .children(self.deny.clone().map(|label| {
                        Button::new("unlock-deny")
                            .ghost()
                            .label(label)
                            .on_click(cx.listener(|_, _, _, cx| cx.emit(UnlockEvent::Denied)))
                    }))
                    .child(
                        Button::new("unlock-submit")
                            .primary()
                            .when(wide, |button| button.flex_1())
                            .label(t(if busy == Some(Method::Password) { "unlock.unlocking" } else { "unlock.unlock" }))
                            .disabled(busy.is_some() || empty)
                            .on_click(cx.listener(|this, _, window, cx| this.submit(Method::Password, window, cx))),
                    ),
            )
            .when(others, |form| {
                let line = || div().h(px(1.)).flex_1().bg(cx.theme().border);
                let or = wide
                    .then(|| div().text_size(px(13.)).text_color(cx.theme().muted_foreground).child(t("unlock.or")));
                let divider = div().flex().items_center().gap_3().child(line());
                form.child(match or {
                    Some(or) => divider.child(or).child(line()),
                    None => divider,
                })
            })
            .children((quick || key.is_some()).then(|| {
                div()
                    .flex()
                    .gap_2()
                    .map(|methods| if wide && !self.key_open { methods.items_end() } else { methods.flex_col() })
                    .when(quick, |methods| {
                        let (short, long) = if fingerprint {
                            ("unlock.short_fingerprint", "unlock.with_fingerprint")
                        } else {
                            ("unlock.short_system", "unlock.with_system")
                        };
                        methods.child(
                            Button::new("unlock-quick")
                                .outline()
                                .when(wide && !self.key_open, |button| button.flex_1())
                                .icon(Icon::empty().path(icons::path("fingerprint")))
                                .label(t(if wide { short } else { long }))
                                .accessibility_label(t(long))
                                .disabled(busy.is_some())
                                .on_click(cx.listener(|this, _, window, cx| this.submit(Method::Quick, window, cx))),
                        )
                    })
                    .children(key.map(|key| self.key_section(key, busy, cx).when(wide, |section| section.flex_1())))
            }))
            .children(hint.map(|text| div().text_size(px(13.)).text_color(cx.theme().muted_foreground).child(text)))
    }
}
