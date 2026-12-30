//! O gerador de senhas. Quem gera é o serviço local.

use gpui_kit::component::ActiveTheme;
use gpui_kit::component::button::{Button, ButtonVariants};
use gpui_kit::component::slider::{Slider, SliderEvent, SliderState};
use gpui_kit::component::switch::Switch;
use gpui_kit::prelude::*;
use gpui_kit::{Context, Entity, EventEmitter, FontWeight, SharedString, Subscription, Window, div, px};
use serde_json::json;

use super::parts::{heading, icon_button, label, segmented};
use crate::i18n::{t, tn};
use crate::state::AppState;

pub enum GeneratorEvent {
    Use,
    Cancel,
}

pub struct Generator {
    state: Entity<AppState>,
    words: bool,
    symbols: bool,
    length: Entity<SliderState>,
    count: Entity<SliderState>,
    _subscriptions: Vec<Subscription>,
}

impl EventEmitter<GeneratorEvent> for Generator {}

impl Generator {
    pub fn new(state: Entity<AppState>, cx: &mut Context<Self>) -> Self {
        let slider = |min: f32, max: f32, value: f32, cx: &mut Context<Self>| {
            cx.new(|_| SliderState::new().min(min).max(max).step(1.).default_value(value))
        };
        let (length, count) = (slider(8., 40., 20., cx), slider(3., 8., 4., cx));
        let mut subscriptions = vec![cx.observe(&state, |_, _, cx| cx.notify())];
        for slider in [&length, &count] {
            subscriptions.push(cx.subscribe(slider, |this, _, event: &SliderEvent, cx| {
                if matches!(event, SliderEvent::Change(_)) {
                    this.generate(cx);
                }
            }));
        }
        let this = Self { state, words: false, symbols: true, length, count, _subscriptions: subscriptions };
        this.generate(cx);
        this
    }

    fn size(&self, cx: &Context<Self>) -> i64 {
        let slider = if self.words { &self.count } else { &self.length };
        slider.read(cx).value().start() as i64
    }

    fn generate(&self, cx: &mut Context<Self>) {
        let size = self.size(cx);
        let options = if self.words {
            json!({ "kind": "passphrase", "words": size })
        } else {
            json!({ "kind": "password", "length": size, "symbols": self.symbols })
        };
        self.state.update(cx, |state, cx| state.act(cx, |store| store.generate(options)));
        cx.notify();
    }
}

impl Render for Generator {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let generated = self.state.read(cx).store.generated.as_ref();
        let text: SharedString = generated.and_then(|g| g.0.as_str()).unwrap_or_default().to_owned().into();
        let size = self.size(cx);
        let this = cx.entity().downgrade();
        let (slider, name) = if self.words {
            (&self.count, tn("generator.words", size))
        } else {
            (&self.length, tn("generator.length", size))
        };
        div()
            .flex()
            .flex_col()
            .gap(px(18.))
            .child(heading("dialog-title", t("generator.title"), px(18.)))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .p_3()
                    .rounded(cx.theme().radius)
                    .bg(cx.theme().muted)
                    .child(label("generated", text.clone()).flex_1().min_w_0().min_h(px(44.)).text_size(px(16.)))
                    .child(
                        icon_button("regenerate", "refresh-cw", t("generator.again"))
                            .on_click(cx.listener(|this, _, _, cx| this.generate(cx))),
                    ),
            )
            .child(
                segmented(
                    &["generate-characters", "generate-words"],
                    vec![t("generator.characters"), t("generator.passphrase")],
                    Some(usize::from(self.words)),
                    cx,
                    move |at, _, cx| {
                        let _ = this.update(cx, |this, cx| {
                            this.words = at == 1;
                            this.generate(cx);
                        });
                    },
                )
                .self_start(),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .child(label("generator-size", name.clone()).font_weight(FontWeight::MEDIUM))
                    .child(Slider::new(slider).accessibility_label(name)),
            )
            .children((!self.words).then(|| {
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .font_weight(FontWeight::MEDIUM)
                    .child(t("generator.symbols"))
                    .child(
                        Switch::new("generator-symbols")
                            .checked(self.symbols)
                            .accessibility_label(t("generator.symbols"))
                            .on_click(cx.listener(|this, on: &bool, _, cx| {
                                this.symbols = *on;
                                this.generate(cx);
                            })),
                    )
            }))
            .child(
                div()
                    .flex()
                    .justify_end()
                    .gap_2()
                    .child(
                        Button::new("generator-cancel")
                            .ghost()
                            .label(t("prompt.cancel"))
                            .on_click(cx.listener(|_, _, _, cx| cx.emit(GeneratorEvent::Cancel))),
                    )
                    .child(
                        Button::new("generator-use")
                            .primary()
                            .label(t("generator.use"))
                            .on_click(cx.listener(|_, _, _, cx| cx.emit(GeneratorEvent::Use))),
                    ),
            )
    }
}
