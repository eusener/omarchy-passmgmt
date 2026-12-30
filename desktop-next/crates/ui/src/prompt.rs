//! O cartão de um pedido. No protótipo, só o de destravar, sem daemon.

use std::time::Duration;

use gpui_kit::component::ActiveTheme;
use gpui_kit::component::button::{Button, ButtonVariants};
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::prelude::*;
use gpui_kit::{
    Animation, AnimationExt, App, Context, Entity, EventEmitter, KeyDownEvent, Pixels, Subscription, Window, div, px,
    size,
};

use crate::theme::PANEL_RADIUS;

const MARGIN: Pixels = px(8.);
/// Largura do cartão; a superfície tem a margem dos dois lados.
const WIDTH: Pixels = px(460.);
pub const SURFACE: gpui_kit::Size<Pixels> = gpui_kit::Size { width: px(476.), height: px(262.) };

pub enum PromptEvent {
    Drawn,
    Active(bool),
    Typed(String),
    Submitted(String),
    Denied,
}

/// Como o cartão aparece na superfície que o sistema deu.
#[derive(Clone, Copy, PartialEq)]
pub enum Look {
    /// Desce da borda de cima, que é a da barra.
    Drop,
    /// Já no lugar: animações desligadas, ou a janela recriada para ter o foco.
    Still,
    /// Janela comum, que o compositor pode esticar: o cartão fica no centro.
    Modal,
}

pub struct PromptPanel {
    password: Entity<InputState>,
    look: Look,
    drawn: bool,
    _subscriptions: Vec<Subscription>,
}

impl EventEmitter<PromptEvent> for PromptPanel {}

impl PromptPanel {
    /// `typed` mantém o texto quando a janela é recriada para recuperar o foco.
    pub fn new(typed: String, look: Look, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let password = cx.new(|cx| InputState::new(window, cx).masked(true));
        password.update(cx, |state, cx| {
            // `insert`, e não `default_value`, que deixa o cursor no começo.
            state.insert(typed, window, cx);
            state.focus(window, cx);
        });
        let subscriptions = vec![
            cx.subscribe(&password, |_, state, event: &InputEvent, cx| {
                let text = state.read(cx).value().to_string();
                match event {
                    InputEvent::Change => cx.emit(PromptEvent::Typed(text)),
                    InputEvent::PressEnter { .. } => cx.emit(PromptEvent::Submitted(text)),
                    _ => {}
                }
            }),
            cx.observe_window_activation(window, |_, window, cx| {
                cx.emit(PromptEvent::Active(window.is_window_active()));
            }),
        ];
        Self { password, look, drawn: false, _subscriptions: subscriptions }
    }

    fn submit(&mut self, cx: &mut Context<Self>) {
        let text = self.password.read(cx).value().to_string();
        cx.emit(PromptEvent::Submitted(text));
    }
}

fn card(cx: &App) -> gpui_kit::Div {
    div()
        .flex()
        .flex_col()
        .gap_3()
        .w_full()
        .max_w(WIDTH)
        .p_5()
        .rounded(PANEL_RADIUS)
        .border_1()
        .border_color(cx.theme().border)
        .bg(cx.theme().background)
        .text_color(cx.theme().foreground)
}

impl Render for PromptPanel {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if !self.drawn {
            self.drawn = true;
            cx.on_next_frame(window, |_, window, cx| {
                cx.emit(PromptEvent::Drawn);
                cx.emit(PromptEvent::Active(window.is_window_active()));
            });
        }
        let card = card(cx)
            .child(
                div()
                    .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                    .child("A extensão do navegador pediu para destravar o cofre"),
            )
            .child(
                div()
                    .text_sm()
                    .text_color(cx.theme().muted_foreground)
                    .child("Destrave abaixo para continuar ou negue o pedido."),
            )
            .child(div().text_sm().child("Senha mestra"))
            .child(Input::new(&self.password).aria_label("Senha mestra"))
            .child(
                div()
                    .flex()
                    .justify_end()
                    .gap_2()
                    .child(
                        Button::new("deny")
                            .ghost()
                            .label("Negar")
                            .on_click(cx.listener(|_, _, _, cx| cx.emit(PromptEvent::Denied))),
                    )
                    .child(
                        Button::new("unlock")
                            .primary()
                            .label("Destravar")
                            .on_click(cx.listener(|this, _, _, cx| this.submit(cx))),
                    ),
            );
        let body = div()
            .size_full()
            .p(MARGIN)
            .font_family(cx.theme().font_family.clone())
            .text_size(cx.theme().font_size)
            .capture_key_down(cx.listener(|_, event: &KeyDownEvent, window, cx| match event.keystroke.key.as_str() {
                "escape" => cx.emit(PromptEvent::Denied),
                "tab" => {
                    if event.keystroke.modifiers.shift {
                        window.focus_prev(cx);
                    } else {
                        window.focus_next(cx);
                    }
                    cx.stop_propagation();
                }
                _ => {}
            }));
        // O painel acompanha a altura do cartão.
        let body = body.when(self.look != Look::Modal, |body| {
            body.on_children_prepainted(|bounds, window, _| {
                if let Some(card) = bounds.first() {
                    let height = card.size.height.ceil() + MARGIN * 2.;
                    if window.viewport_size().height != height {
                        window.resize(size(window.viewport_size().width, height));
                    }
                }
            })
        });
        match self.look {
            Look::Drop => body
                .overflow_hidden()
                .child(card.with_animation("drop", Animation::new(Duration::from_millis(180)), |card, t| {
                    card.mt(-SURFACE.height * (1. - t))
                }))
                .into_any_element(),
            Look::Still => body.child(card).into_any_element(),
            Look::Modal => body.flex().items_center().justify_center().child(card).into_any_element(),
        }
    }
}
