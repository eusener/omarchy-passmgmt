//! A Watchtower: contagens, grupos de alertas e as ações de cada item.

use gpui_kit::base::TestSupportExt;
use gpui_kit::component::button::{Button, ButtonVariants};
use gpui_kit::component::{ActiveTheme, Disableable, Icon};
use gpui_kit::prelude::*;
use gpui_kit::{AnyElement, Context, FontWeight, Role, SharedString, div, px};

use super::MainWindow;
use super::parts::{card, heading, label, row};
use crate::i18n::{t, tf};
use crate::icons;
use crate::quick::item_tile;
use crate::store::{Group, Intent, Item, Store};

fn names(group: Group) -> (&'static str, &'static str, &'static str) {
    match group {
        Group::Breached => ("breached", "watchtower.breached", "watchtower.breached_tip"),
        Group::Reused => ("reused", "watchtower.reused", "watchtower.reused_tip"),
        Group::Weak => ("weak", "watchtower.weak", "watchtower.weak_tip"),
        Group::No2fa => ("no-2fa", "watchtower.no_2fa", "watchtower.no_2fa_tip"),
    }
}

impl MainWindow {
    pub(super) fn watchtower(&self, cx: &mut Context<Self>) -> AnyElement {
        let store = &self.state.read(cx).store;
        let (checking, enabled) = (store.checking, store.watchtower.as_ref().is_none_or(|w| w.enabled));
        let groups: Vec<(Group, Vec<Item>)> = Group::ALL
            .into_iter()
            .map(|group| (group, store.watchtower.as_ref().map(|w| w.group(group).to_vec()).unwrap_or_default()))
            .collect();
        let clear = store.watchtower.as_ref().is_some_and(|w| w.is_clear());
        let header = div()
            .flex()
            .items_center()
            .gap_4()
            .child(
                div().flex_1().child(heading("page-title", t("watchtower.title"), px(22.))).child(
                    label("watchtower-note", t(if enabled { "watchtower.note" } else { "watchtower.off" }))
                        .text_color(cx.theme().muted_foreground),
                ),
            )
            .child(
                Button::new("check")
                    .outline()
                    .icon(Icon::empty().path(icons::path("refresh-cw")))
                    .label(t(if checking { "watchtower.checking" } else { "watchtower.check" }))
                    .disabled(checking || !enabled)
                    .on_click(cx.listener(|this, _, _, cx| this.act(cx, Store::check))),
            );
        let counts = groups.iter().map(|(group, items)| {
            let (id, name, _) = names(*group);
            let color = match group {
                Group::Breached => cx.theme().danger,
                Group::Reused | Group::Weak => cx.theme().warning,
                Group::No2fa => cx.theme().info,
            };
            card(cx)
                .flex_1()
                .min_w_0()
                .px_4()
                .py(px(14.))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .text_color(cx.theme().muted_foreground)
                        .child(div().size(px(8.)).flex_none().rounded_full().bg(color))
                        .child(div().truncate().child(t(name))),
                )
                .child(
                    label(SharedString::from(format!("count-{id}")), items.len().to_string())
                        .mt_1()
                        .text_size(px(28.))
                        .font_weight(FontWeight::SEMIBOLD),
                )
        });
        let counts = div().flex().flex_none().gap_3().children(counts);
        let sections: Vec<AnyElement> = groups
            .iter()
            .filter(|(_, items)| !items.is_empty())
            .map(|(group, items)| {
                let (id, name, tip) = names(*group);
                let rows: Vec<AnyElement> =
                    items.iter().enumerate().map(|(at, item)| self.alert_row(id, at, item, cx)).collect();
                card(cx)
                    .overflow_hidden()
                    .child(
                        row(true, cx)
                            .bg(cx.theme().sidebar)
                            .child(div().flex_1().font_weight(FontWeight::SEMIBOLD).child(format!(
                                "{} ({})",
                                t(name),
                                items.len()
                            )))
                            .child(div().text_size(px(13.)).text_color(cx.theme().muted_foreground).child(t(tip))),
                    )
                    .children(rows)
                    .into_any_element()
            })
            .collect();
        div()
            .id("watchtower")
            .flex_1()
            .min_w_0()
            .overflow_y_scroll()
            .px(px(32.))
            .py(px(24.))
            .flex()
            .flex_col()
            .gap_5()
            .child(header)
            .child(counts)
            .children(sections)
            .when(clear, |page| {
                page.child(
                    card(cx).p(px(48.)).child(
                        label("watchtower-clear", t("watchtower.clear"))
                            .text_center()
                            .text_color(cx.theme().muted_foreground),
                    ),
                )
            })
            .into_any_element()
    }

    fn alert_row(&self, group: &'static str, at: usize, item: &Item, cx: &mut Context<Self>) -> AnyElement {
        let writable = self.state.read(cx).store.can_write(&item.key.vault);
        let subtitle = if item.subtitle.is_empty() {
            item.vault_name.clone()
        } else {
            format!("{} · {}", item.subtitle, item.vault_name)
        };
        let (ignore, fix) = (item.key.clone(), item.key.clone());
        let id = |action: &str| SharedString::from(format!("{action}-{group}-{at}"));
        row(false, cx)
            .id(id("alert"))
            .test_support()
            .role(Role::ListItem)
            .aria_label(format!("{}, {subtitle}", item.title))
            .child(item_tile(item, cx))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(div().truncate().font_weight(FontWeight::MEDIUM).child(item.title.clone()))
                    .child(div().truncate().text_size(px(13.)).text_color(cx.theme().muted_foreground).child(subtitle)),
            )
            .when(writable, |row| {
                row.child(
                    Button::new(id("ignore"))
                        .ghost()
                        .label(t("watchtower.ignore"))
                        .accessibility_label(tf("watchtower.ignore_item", &[("item", &item.title)]))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.act(cx, |store| store.ignore(ignore.clone(), true));
                        })),
                )
                .child(
                    Button::new(id("fix"))
                        .outline()
                        .label(t("watchtower.fix"))
                        .accessibility_label(tf("watchtower.fix_item", &[("item", &item.title)]))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.act(cx, |store| store.request(Intent::Edit(fix.clone())));
                        })),
                )
            })
            .into_any_element()
    }
}
