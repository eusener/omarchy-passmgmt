//! A barra lateral: filtros, cofres, categorias, segurança e ferramentas.

use gpui_kit::base::TestSupportExt;
use gpui_kit::component::ActiveTheme;
use gpui_kit::prelude::*;
use gpui_kit::{AnyElement, Context, FontWeight, Hsla, Role, SharedString, Window, div, px};

use super::MainWindow;
use super::dialogs::Dialog;
use super::parts::{icon, icon_button, label};
use crate::i18n::{t, tf};
use crate::icons;
use crate::store::{Filter, Group, Page, Store, SyncState};

/// Uma linha da barra lateral.
struct Entry {
    id: SharedString,
    icon: &'static str,
    color: Option<Hsla>,
    label: SharedString,
    count: Option<usize>,
    shared: bool,
    on: bool,
}

const KINDS: [(&str, &str, &str); 6] = [
    ("login", "key-round", "sidebar.logins"),
    ("card", "credit-card", "sidebar.cards"),
    ("secure_note", "file-text", "sidebar.notes"),
    ("identity", "user", "sidebar.identities"),
    ("wifi_network", "wifi", "sidebar.networks"),
    ("ssh_key", "terminal", "sidebar.ssh_keys"),
];

impl MainWindow {
    fn entry(
        &self,
        entry: Entry,
        go: impl Fn(&mut Self, &mut Window, &mut Context<Self>) + 'static,
        cx: &Context<Self>,
    ) -> AnyElement {
        let mut name = entry.label.to_string();
        if entry.shared {
            name += &format!(", {}", t("sidebar.shared"));
        }
        if let Some(count) = entry.count {
            name += &format!(", {count}");
        }
        div()
            .id(entry.id)
            .test_support()
            .role(Role::Button)
            .aria_label(name)
            .aria_selected(entry.on)
            .tab_index(0)
            .flex()
            .flex_none()
            .items_center()
            .gap_2()
            .h(px(28.))
            .px_2()
            .rounded(cx.theme().radius)
            .border_1()
            .border_color(gpui_kit::transparent_black())
            .cursor_pointer()
            .focus_visible(|row| row.border_color(cx.theme().ring))
            .map(|row| {
                if entry.on {
                    row.bg(cx.theme().sidebar_accent).font_weight(FontWeight::MEDIUM)
                } else {
                    row.hover(|row| row.bg(cx.theme().list_hover))
                }
            })
            .child(icon(entry.icon, px(16.), entry.color.unwrap_or(cx.theme().foreground)))
            .child(div().flex_1().min_w_0().truncate().child(entry.label))
            .children(entry.shared.then(|| icon("users", px(14.), cx.theme().foreground)))
            .children(entry.count.map(|n| div().text_size(px(13.)).child(n.to_string())))
            .on_click(cx.listener(move |this, _, window, cx| go(this, window, cx)))
            .into_any_element()
    }

    fn filter_entry(
        &self,
        id: impl Into<SharedString>,
        icon: &'static str,
        label: SharedString,
        filter: Filter,
        cx: &Context<Self>,
    ) -> (Entry, Filter) {
        let store = &self.state.read(cx).store;
        let on = store.page == Page::Items && store.filter == filter;
        let count = store.loaded.then(|| store.count(&filter));
        (Entry { id: id.into(), icon, color: None, label, count, shared: false, on }, filter)
    }

    fn show_filter(&mut self, filter: Filter, cx: &mut Context<Self>) {
        self.act(cx, |store| {
            store.show_filter(filter);
            Vec::new()
        });
        self.reveal_cursor(cx);
    }

    pub(super) fn show_page(&mut self, page: Page, cx: &mut Context<Self>) {
        if page == Page::Settings {
            self.autostart = self.services.autostart.enabled();
        }
        self.act(cx, |store| {
            store.page = page;
            Vec::new()
        });
    }

    pub(super) fn sidebar(&self, cx: &mut Context<Self>) -> AnyElement {
        let store = &self.state.read(cx).store;
        let colors = [cx.theme().info, cx.theme().success, cx.theme().warning];
        let filter = |(entry, filter): (Entry, Filter)| {
            self.entry(entry, move |this, _, cx| this.show_filter(filter.clone(), cx), cx)
        };
        let items = vec![
            filter(self.filter_entry("nav-all", "layout-grid", t("sidebar.all"), Filter::All, cx)),
            filter(self.filter_entry("nav-favorites", "star", t("sidebar.favorites"), Filter::Favorites, cx)),
        ];
        let vaults = store.vaults.iter().enumerate().map(|(at, vault)| {
            let (entry, by) = self.filter_entry(
                format!("nav-vault-{at}"),
                icons::for_vault(&vault.name),
                vault.name.clone().into(),
                Filter::Vault(vault.id.clone()),
                cx,
            );
            filter((Entry { color: Some(colors[at % colors.len()]), shared: vault.shared, ..entry }, by))
        });
        let vaults = vaults.collect();
        let kinds = KINDS
            .iter()
            .map(|(kind, icon, label)| {
                filter(self.filter_entry(format!("nav-{kind}"), icon, t(label), Filter::Kind(kind), cx))
            })
            .collect();
        let breached = store.watchtower.as_ref().map(|w| w.group(Group::Breached).len());
        let watchtower = Entry {
            id: "nav-watchtower".into(),
            icon: "shield",
            color: None,
            label: t("watchtower.title"),
            count: breached,
            shared: false,
            on: store.page == Page::Watchtower,
        };
        // Funções que ficam no app atual.
        let elsewhere = |id: &'static str, icon: &'static str, label: &'static str| {
            let entry =
                Entry { id: id.into(), icon, color: None, label: t(label), count: None, shared: false, on: false };
            self.entry(
                entry,
                move |this, window, cx| this.open_dialog(Dialog::CurrentApp(t(label), None), window, cx),
                cx,
            )
        };
        let security = vec![
            self.entry(watchtower, |this, _, cx| this.show_page(Page::Watchtower, cx), cx),
            elsewhere("nav-integrity", "fingerprint", "sidebar.integrity"),
        ];
        let tools = vec![
            elsewhere("nav-trash", "trash", "sidebar.trash"),
            elsewhere("nav-import", "archive", "sidebar.import"),
            elsewhere("nav-wifi", "wifi", "sidebar.wifi"),
        ];
        let group = |name: Option<SharedString>, rows: Vec<AnyElement>| {
            div()
                .flex()
                .flex_col()
                .gap(px(2.))
                .children(name.map(|name| {
                    div()
                        .px_2()
                        .pb_1()
                        .text_size(px(12.))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(cx.theme().muted_foreground)
                        .child(name)
                }))
                .children(rows)
        };
        let groups = div()
            .id("nav")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .px_3()
            .flex()
            .flex_col()
            .gap_2()
            .child(group(None, items))
            .child(group(Some(t("sidebar.vaults")), vaults))
            .child(group(Some(t("sidebar.categories")), kinds))
            .child(group(Some(t("sidebar.security")), security))
            .child(group(Some(t("sidebar.tools")), tools));
        let header = div()
            .flex()
            .flex_none()
            .items_center()
            .gap_2()
            .pl_5()
            .pr_3()
            .py_3()
            .child(icon("key-round", px(18.), cx.theme().foreground))
            .child(div().flex_1().text_size(px(15.)).font_weight(FontWeight::MEDIUM).child(t("app.name")))
            .child(
                icon_button("new-item", "plus", t("new.title"))
                    .on_click(cx.listener(|this, _, window, cx| this.open_dialog(Dialog::New, window, cx))),
            );
        div()
            .w(px(240.))
            .flex_none()
            .flex()
            .flex_col()
            .bg(cx.theme().sidebar)
            .border_r_1()
            .border_color(cx.theme().border)
            .child(header)
            .child(groups)
            .child(self.status_bar(cx))
            .into_any_element()
    }

    fn status_bar(&self, cx: &mut Context<Self>) -> AnyElement {
        let (text, color) = match self.state.read(cx).store.sync {
            SyncState::Idle => (t("sync.idle"), cx.theme().success),
            SyncState::Syncing => (t("sync.syncing"), cx.theme().muted_foreground),
            SyncState::Offline => (t("sync.offline"), cx.theme().warning),
            SyncState::Error => (t("sync.error"), cx.theme().danger),
        };
        div()
            .flex()
            .flex_none()
            .items_center()
            .gap_1()
            .pl_5()
            .pr_3()
            .py_2()
            .border_t_1()
            .border_color(cx.theme().border)
            .child(div().size(px(8.)).flex_none().rounded_full().bg(color))
            .child(label("sync-state", text).flex_1().min_w_0().pl_1().text_size(px(13.)))
            .child(
                icon_button("open-settings", "settings", t("settings.title"))
                    .on_click(cx.listener(|this, _, _, cx| this.show_page(Page::Settings, cx))),
            )
            .child(
                icon_button("lock", "lock", tf("sidebar.lock", &[("keys", "Ctrl L")]))
                    .on_click(cx.listener(|this, _, _, cx| this.act(cx, Store::lock))),
            )
            .into_any_element()
    }
}
