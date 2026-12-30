//! A lista de itens, com a busca dentro do filtro. Só as linhas à vista existem.

use std::ops::Range;

use gpui_kit::base::TestSupportExt;
use gpui_kit::component::ActiveTheme;
use gpui_kit::component::input::{Input, MoveDown, MoveUp};
use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, Context, FontWeight, KeyDownEvent, Role, ScrollStrategy, SharedString, Window, div, px, uniform_list,
};

use super::MainWindow;
use super::parts::{empty, icon, label};
use crate::i18n::t;
use crate::quick::{item_tile, key};
use crate::store::{Filter, Group, Intent, Item, Store};

impl MainWindow {
    fn caption(store: &Store) -> SharedString {
        match &store.filter {
            Filter::All => t("sidebar.all"),
            Filter::Favorites => t("sidebar.favorites"),
            Filter::Vault(id) => store.vault_name(id).to_owned().into(),
            Filter::Kind("login") => t("sidebar.logins"),
            Filter::Kind("card") => t("sidebar.cards"),
            Filter::Kind("secure_note") => t("sidebar.notes"),
            Filter::Kind("identity") => t("sidebar.identities"),
            Filter::Kind("wifi_network") => t("sidebar.networks"),
            Filter::Kind(_) => t("sidebar.ssh_keys"),
        }
    }

    pub(super) fn reveal_cursor(&self, cx: &Context<Self>) {
        self.scroll.scroll_to_item(self.state.read(cx).store.cursor, ScrollStrategy::Nearest);
    }

    fn step(&mut self, by: isize, cx: &mut Context<Self>) {
        self.act(cx, |store| {
            store.step(by);
            Vec::new()
        });
        self.reveal_cursor(cx);
    }

    pub(super) fn open_at_cursor(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let store = &self.state.read(cx).store;
        let Some(key) = store.listed.get(store.cursor).map(|i| i.key.clone()) else { return };
        self.list_focus.focus(window, cx);
        self.act(cx, |store| store.request(Intent::Select(key)));
    }

    fn on_list_key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let last = self.state.read(cx).store.listed.len() as isize;
        match event.keystroke.key.as_str() {
            "up" => self.step(-1, cx),
            "down" => self.step(1, cx),
            "pageup" => self.step(-8, cx),
            "pagedown" => self.step(8, cx),
            "home" => self.step(-last, cx),
            "end" => self.step(last, cx),
            "enter" | "space" => self.open_at_cursor(window, cx),
            _ => return,
        }
        cx.stop_propagation();
    }

    fn list_row(item: &Item, at: usize, state: (bool, bool, bool), cx: &mut Context<Self>) -> AnyElement {
        let (selected, at_cursor, breached) = state;
        let subtitle: SharedString = if item.subtitle.is_empty() {
            t(crate::fields::kind_label(&item.kind))
        } else {
            item.subtitle.clone().into()
        };
        let mut name = format!("{}, {subtitle}", item.title);
        if breached {
            name += &format!(", {}", t("list.breached"));
        }
        div()
            .id(("item", at))
            .test_support()
            .role(Role::ListBoxOption)
            .aria_label(name)
            .aria_selected(selected)
            .h(px(58.))
            .pb(px(2.))
            .child(
                div()
                    .size_full()
                    .flex()
                    .items_center()
                    .gap_3()
                    .px(px(10.))
                    .rounded(cx.theme().radius)
                    .border_1()
                    .border_color(gpui_kit::transparent_black())
                    .map(|row| {
                        if selected {
                            row.bg(cx.theme().list_active).border_color(cx.theme().list_active_border)
                        } else {
                            row.hover(|row| row.bg(cx.theme().list_hover))
                        }
                    })
                    .when(at_cursor, |row| row.border_color(cx.theme().ring))
                    .child(item_tile(item, cx))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .child(div().truncate().font_weight(FontWeight::MEDIUM).child(item.title.clone()))
                            .child(
                                div()
                                    .truncate()
                                    .text_size(px(13.))
                                    .text_color(cx.theme().muted_foreground)
                                    .child(subtitle),
                            ),
                    )
                    .children(breached.then(|| icon("triangle-alert", px(16.), cx.theme().danger))),
            )
            .on_click(cx.listener(move |this, _, window, cx| {
                let key = this.state.read(cx).store.listed.get(at).map(|i| i.key.clone());
                if let Some(key) = key {
                    this.list_focus.focus(window, cx);
                    this.act(cx, |store| {
                        store.cursor = at;
                        store.request(Intent::Select(key))
                    });
                }
            }))
            .into_any_element()
    }

    pub(super) fn list(&self, cx: &mut Context<Self>) -> AnyElement {
        let store = &self.state.read(cx).store;
        let (count, caption, loaded) = (store.listed.len(), Self::caption(store), store.loaded);
        let search = div()
            .px_3()
            .pt_3()
            .pb_2()
            .capture_action(cx.listener(|this, _: &MoveUp, _, cx| {
                this.step(-1, cx);
                cx.stop_propagation();
            }))
            .capture_action(cx.listener(|this, _: &MoveDown, _, cx| {
                this.step(1, cx);
                cx.stop_propagation();
            }))
            .child(
                Input::new(&self.search)
                    .id("search")
                    .aria_label(t("list.search"))
                    .prefix(icon("search", px(16.), cx.theme().muted_foreground))
                    .suffix(key("Ctrl F", cx)),
            );
        let header = div()
            .flex()
            .justify_between()
            .px(px(22.))
            .pb(px(6.))
            .text_size(px(12.))
            .text_color(cx.theme().muted_foreground)
            .child(label("list-caption", caption.clone()).font_weight(FontWeight::MEDIUM))
            .children(loaded.then(|| label("list-count", count.to_string())));
        let rows = if !loaded {
            div().into_any_element()
        } else if count == 0 {
            empty("list-empty", t("list.empty"), cx).into_any_element()
        } else {
            uniform_list(
                "items",
                count,
                cx.processor(|this, range: Range<usize>, window, cx| {
                    let focused =
                        this.list_focus.is_focused(window) || window.focused(cx) == Some(this.search_focus(cx));
                    let store = &this.state.read(cx).store;
                    let rows: Vec<_> = range
                        .filter_map(|at| {
                            let item = store.listed.get(at)?;
                            let breached = store.watchtower.as_ref().is_some_and(|w| w.has(Group::Breached, &item.key));
                            let selected = store.selected.as_ref() == Some(&item.key);
                            Some((at, item.clone(), (selected, focused && store.cursor == at, breached)))
                        })
                        .collect();
                    rows.into_iter().map(|(at, item, state)| Self::list_row(&item, at, state, cx)).collect::<Vec<_>>()
                }),
            )
            .track_scroll(&self.scroll)
            .flex_1()
            .min_h_0()
            .px_3()
            .into_any_element()
        };
        div()
            .w(px(310.))
            .flex_none()
            .flex()
            .flex_col()
            .border_r_1()
            .border_color(cx.theme().border)
            .child(search)
            .child(header)
            .child(
                div()
                    .id("item-list")
                    .test_support()
                    .role(Role::ListBox)
                    .aria_label(caption)
                    .track_focus(&self.list_focus)
                    .on_key_down(cx.listener(Self::on_list_key))
                    .flex_1()
                    .min_h_0()
                    .flex()
                    .flex_col()
                    .child(rows),
            )
            .into_any_element()
    }

    fn search_focus(&self, cx: &gpui_kit::App) -> gpui_kit::FocusHandle {
        gpui_kit::Focusable::focus_handle(self.search.read(cx), cx)
    }
}
