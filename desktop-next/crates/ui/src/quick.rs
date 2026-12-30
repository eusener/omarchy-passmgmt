//! O acesso rápido: busca um item e copia a senha, o usuário ou o código 2FA.

use std::time::Duration;

use gpui_kit::base::TestSupportExt;
use gpui_kit::component::ActiveTheme;
use gpui_kit::component::Sizable;
use gpui_kit::component::button::{Button, ButtonVariants};
use gpui_kit::component::input::{Input, InputEvent, InputState, MoveDown, MoveUp};
use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, App, Context, Entity, EventEmitter, FontWeight, KeyDownEvent, Pixels, Role, ScrollStrategy,
    SharedString, Size, Subscription, UniformListScrollHandle, Window, div, px, svg, uniform_list,
};

use crate::i18n::{t, tf};
use crate::icons;
use crate::panel::{self, Chrome, Look, PanelEvent};
use crate::state::AppState;
use crate::store::{CopyFailure, CopyField, Item, Link};
use crate::unlock::{Draft, UnlockForm};

pub const WIDTH: Pixels = px(640.);
const ROW: Pixels = px(56.);
const LIST: Pixels = px(352.);

pub fn surface() -> Size<Pixels> {
    panel::surface(WIDTH, px(470.))
}

pub struct QuickPanel {
    state: Entity<AppState>,
    chrome: Chrome,
    query: Entity<InputState>,
    form: Option<Entity<UnlockForm>>,
    scroll: UniformListScrollHandle,
    was_active: bool,
    drawn: bool,
    _subscriptions: Vec<Subscription>,
}

impl EventEmitter<PanelEvent> for QuickPanel {}

/// O ícone de um item, igual na lista, na Watchtower e aqui.
pub fn item_tile(item: &Item, cx: &App) -> gpui_kit::Div {
    tile(&item.kind, &item.title, &item.site, px(34.), cx)
}

pub fn tile(kind: &str, title: &str, site: &str, size: Pixels, cx: &App) -> gpui_kit::Div {
    let icon = icons::for_item(kind, title, site);
    let (color, background) = if cx.theme().mode.is_dark() { icon.hue.dark } else { icon.hue.light };
    div()
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .size(size)
        .rounded(cx.theme().radius)
        .bg(gpui_kit::rgba(background))
        .child(svg().path(icons::path(icon.name)).size((size * 0.53).round()).text_color(gpui_kit::rgba(color)))
}

/// Uma tecla, desenhada como tecla.
pub(crate) fn key(name: &'static str, cx: &App) -> gpui_kit::Div {
    div()
        .px_1p5()
        .border_1()
        .border_color(cx.theme().border)
        .rounded(px(4.))
        .bg(cx.theme().background)
        .text_size(px(12.))
        .text_color(cx.theme().muted_foreground)
        .child(name)
}

fn failure_text(failure: &CopyFailure) -> SharedString {
    if !failure.missing {
        return t("quick.copy_failed");
    }
    let key = match failure.field {
        CopyField::Password => "quick.no_password",
        CopyField::Username => "quick.no_username",
        CopyField::Totp => "quick.no_totp",
    };
    tf(key, &[("item", &failure.title)])
}

impl QuickPanel {
    pub fn new(state: Entity<AppState>, look: Look, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let query = cx.new(|cx| InputState::new(window, cx).placeholder(t("quick.search")));
        let subscriptions = vec![
            cx.observe_in(&state, window, |this, _, window, cx| this.on_state(window, cx)),
            cx.subscribe(&query, |this, query, event: &InputEvent, cx| match event {
                InputEvent::Change => {
                    let text = query.read(cx).value();
                    this.state.update(cx, |state, cx| state.act(cx, |store| store.search(&text)));
                    this.scroll.scroll_to_item(0, ScrollStrategy::Top);
                }
                InputEvent::PressEnter { .. } => this.copy(CopyField::Password, cx),
                _ => {}
            }),
            cx.observe_window_activation(window, |this, window, cx| {
                let active = window.is_window_active();
                // Como um menu, mas o login do sistema pode tomar o teclado.
                let store = &this.state.read(cx).store;
                if this.was_active && !active && this.chrome.look != Look::Modal && store.unlocking.is_none() {
                    this.leave(cx);
                }
                this.was_active |= active;
            }),
        ];
        query.update(cx, |query, cx| query.focus(window, cx));
        let was_active = window.is_window_active();
        let mut this = Self {
            state,
            chrome: Chrome::new(look, surface().width),
            query,
            form: None,
            scroll: UniformListScrollHandle::new(),
            was_active,
            drawn: false,
            _subscriptions: subscriptions,
        };
        this.on_state(window, cx);
        this
    }

    fn on_state(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let store = &self.state.read(cx).store;
        let locked = store.link == Link::Up && store.status.as_ref().is_some_and(|s| s.locked && s.accounts > 0);
        if store.finished {
            self.leave(cx);
        } else if locked && self.form.is_none() {
            let state = self.state.clone();
            self.form = Some(cx.new(|cx| UnlockForm::new(state, None, Draft::default(), window, cx)));
        } else if store.open() && self.form.take().is_some() {
            self.query.update(cx, |query, cx| query.focus(window, cx));
        } else if store.link != Link::Up {
            self.form = None;
        }
        cx.notify();
    }

    fn leave(&mut self, cx: &mut Context<Self>) {
        if std::mem::replace(&mut self.chrome.leaving, true) {
            return;
        }
        let exit: Duration = self.chrome.exit_time();
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(exit).await;
            let _ = this.update(cx, |_, cx| cx.emit(PanelEvent::Closed));
        })
        .detach();
        cx.notify();
    }

    fn copy(&mut self, field: CopyField, cx: &mut Context<Self>) {
        self.state.update(cx, |state, cx| state.act(cx, |store| store.copy(field)));
    }

    fn step(&mut self, by: isize, cx: &mut Context<Self>) {
        self.state.update(cx, |state, cx| {
            state.store.step(by);
            cx.notify();
        });
        self.scroll.scroll_to_item(self.state.read(cx).store.cursor, ScrollStrategy::Nearest);
    }

    fn on_key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let m = event.keystroke.modifiers;
        match event.keystroke.key.as_str() {
            "escape" => self.leave(cx),
            // Com texto selecionado, o campo já copiou, e a tecla não chega aqui.
            "c" if m.control && self.state.read(cx).store.open() => {
                let field = match (m.shift, m.alt) {
                    (true, _) => CopyField::Username,
                    (_, true) => CopyField::Totp,
                    _ => CopyField::Password,
                };
                self.copy(field, cx);
                cx.stop_propagation();
            }
            _ => {}
        }
        panel::cycle_focus(event, window, cx);
    }

    fn row(item: &Item, at: usize, chosen: bool, cx: &mut Context<Self>) -> AnyElement {
        div()
            .id(("quick-item", at))
            .test_support()
            .role(Role::ListBoxOption)
            .aria_label(item.title.clone())
            .aria_selected(chosen)
            .h(ROW)
            .pb(px(2.))
            .child(
                div()
                    .size_full()
                    .flex()
                    .items_center()
                    .gap_3()
                    .px_2p5()
                    .rounded(cx.theme().radius)
                    .border_1()
                    .map(|row| {
                        if chosen {
                            row.bg(cx.theme().list_active).border_color(cx.theme().list_active_border)
                        } else {
                            row.border_color(gpui_kit::transparent_black()).hover(|row| row.bg(cx.theme().list_hover))
                        }
                    })
                    .child(item_tile(item, cx))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .child(div().truncate().font_weight(FontWeight::MEDIUM).child(item.title.clone()))
                            .child(div().truncate().text_size(px(13.)).text_color(cx.theme().muted_foreground).child(
                                if item.subtitle.is_empty() { &item.vault_name } else { &item.subtitle }.clone(),
                            )),
                    ),
            )
            .on_click(cx.listener(move |this, _, _, cx| {
                this.state.update(cx, |state, cx| {
                    state.store.copy_failure = None;
                    state.store.cursor = at;
                    cx.notify();
                });
            }))
            .into_any_element()
    }

    fn search_card(&self, cx: &mut Context<Self>) -> gpui_kit::Stateful<gpui_kit::Div> {
        let store = &self.state.read(cx).store;
        let (count, loaded) = (store.items.len(), store.open());
        let failure = store.copy_failure.as_ref().map(failure_text);
        let search = div()
            .flex()
            .items_center()
            .gap_3()
            .px_4()
            .py_3()
            .border_b_1()
            .border_color(cx.theme().border)
            .child(svg().path(icons::path("search")).size(px(18.)).flex_none().text_color(cx.theme().foreground))
            .child(
                Input::new(&self.query)
                    .id("quick-query")
                    .aria_label(t("quick.search"))
                    .appearance(false)
                    .large()
                    .flex_1(),
            )
            .child(
                Button::new("quick-close")
                    .ghost()
                    .accessibility_label(t("quick.close"))
                    .child(key("Esc", cx))
                    .on_click(cx.listener(|this, _, _, cx| this.leave(cx))),
            );
        let list = if count == 0 {
            let text = if !loaded {
                SharedString::default()
            } else if store.query.is_empty() {
                t("quick.empty")
            } else {
                t("quick.nothing")
            };
            div()
                .h(LIST)
                .flex()
                .items_center()
                .justify_center()
                .text_color(cx.theme().muted_foreground)
                .child(text)
                .into_any_element()
        } else {
            uniform_list(
                "quick-list",
                count,
                cx.processor(|this, range: std::ops::Range<usize>, _, cx| {
                    let store = &this.state.read(cx).store;
                    let cursor = store.cursor;
                    let items: Vec<(usize, Item)> =
                        range.filter_map(|at| Some((at, store.items.get(at)?.clone()))).collect();
                    items.iter().map(|(at, item)| Self::row(item, *at, *at == cursor, cx)).collect::<Vec<_>>()
                }),
            )
            .track_scroll(&self.scroll)
            .h(LIST - px(16.))
            .m_2()
            .into_any_element()
        };
        let action =
            |id: &'static str, keys: &'static str, label: &'static str, field: CopyField, cx: &mut Context<Self>| {
                Button::new(id)
                    .ghost()
                    .accessibility_label(t(label))
                    .child(div().flex().items_center().gap_2().child(key(keys, cx)).child(t(label)))
                    .on_click(cx.listener(move |this, _, _, cx| this.copy(field, cx)))
            };
        let footer = div()
            .flex()
            .items_center()
            .gap_1()
            .px_2()
            .py_1p5()
            .border_t_1()
            .border_color(cx.theme().border)
            .child(action("quick-password", "Ctrl C", "quick.password", CopyField::Password, cx))
            .child(action("quick-username", "Ctrl ⇧ C", "quick.username", CopyField::Username, cx))
            .child(action("quick-totp", "Ctrl Alt C", "quick.totp", CopyField::Totp, cx))
            .child(
                div()
                    .flex_1()
                    .pr_2()
                    .text_right()
                    .text_size(px(13.))
                    .text_color(cx.theme().muted_foreground)
                    .child(t("quick.navigate")),
            );
        panel::card("quick-card", t("quick.title"), cx)
            .overflow_hidden()
            .child(search)
            .child(list)
            .children(
                failure.map(|text| div().px_4().pb_2().child(panel::notice("quick-notice", text, cx.theme().danger))),
            )
            .child(footer)
    }

    /// Falta uma conta, ou o serviço: diz o que houve.
    fn message_card(&self, no_account: bool, cx: &mut Context<Self>) -> gpui_kit::Stateful<gpui_kit::Div> {
        let (icon, title, text) = if no_account {
            ("user", t("prompt.no_account"), t("prompt.no_account_body"))
        } else {
            ("triangle-alert", t("service.missing"), t("service.missing_body"))
        };
        panel::card("quick-card", title.clone(), cx)
            .p_5()
            .gap_3p5()
            .child(panel::header(icon, title, Some(text), cx))
            .child(
                div()
                    .flex()
                    .justify_end()
                    .gap_2()
                    .child(
                        Button::new("quick-close")
                            .ghost()
                            .label(t("quick.close"))
                            .on_click(cx.listener(|this, _, _, cx| this.leave(cx))),
                    )
                    .when(no_account, |row| {
                        row.child(Button::new("quick-open-app").primary().label(t("app.open_current")).on_click(
                            cx.listener(|this, _, _, cx| {
                                cx.emit(PanelEvent::OpenCurrentApp);
                                this.leave(cx);
                            }),
                        ))
                    }),
            )
    }
}

impl Render for QuickPanel {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if !std::mem::replace(&mut self.drawn, true) {
            panel::after_frame(window, cx, |_, _, cx| cx.emit(PanelEvent::Drawn));
        }
        let store = &self.state.read(cx).store;
        let (link, no_account) = (store.link, store.no_account());
        let card = if let Some(form) = self.form.clone() {
            let title = t("unlock.locked");
            panel::card("quick-card", title.clone(), cx)
                .p_5()
                .gap_3p5()
                .child(panel::header("lock", title, None, cx))
                .child(form)
        } else if no_account || link == Link::Down {
            self.message_card(no_account, cx)
        } else {
            self.search_card(cx)
        };
        let body = div()
            .capture_key_down(cx.listener(Self::on_key))
            .capture_action(cx.listener(|this, _: &MoveUp, _, cx| {
                this.step(-1, cx);
                cx.stop_propagation();
            }))
            .capture_action(cx.listener(|this, _: &MoveDown, _, cx| {
                this.step(1, cx);
                cx.stop_propagation();
            }));
        self.chrome.place(body, card, cx)
    }
}
