//! As Configurações: o tema, que é só deste app, e as opções do serviço, que
//! valem para os dois.

use gpui_kit::base::TestSupportExt;
use gpui_kit::component::button::Button;
use gpui_kit::component::menu::{DropdownMenu, PopupMenuItem};
use gpui_kit::component::switch::Switch;
use gpui_kit::component::{ActiveTheme, Disableable};
use gpui_kit::prelude::*;
use gpui_kit::{AnyElement, Context, FontWeight, SharedString, div, px};
use omapasswd_next_platform::ThemePreference;
use serde_json::{Value, json};

use super::MainWindow;
use super::dialogs::Dialog;
use super::parts::{card, heading, label, row, segmented};
use crate::i18n::{t, tn};

const THEMES: [ThemePreference; 3] = [ThemePreference::System, ThemePreference::Light, ThemePreference::Dark];

/// As escolhas oferecidas e, se for outra, a que vale agora.
pub fn choices(offered: &[i64], current: Option<i64>) -> Vec<i64> {
    let mut all = offered.to_vec();
    if let Some(current) = current.filter(|c| !all.contains(c)) {
        all.push(current);
        all.sort_unstable();
    }
    all
}

impl MainWindow {
    fn setting_row(
        first: bool,
        name: SharedString,
        tip: SharedString,
        control: impl IntoElement,
        cx: &Context<Self>,
    ) -> AnyElement {
        row(first, cx)
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(div().font_weight(FontWeight::MEDIUM).child(name))
                    .child(div().text_size(px(13.)).text_color(cx.theme().muted_foreground).child(tip)),
            )
            .child(control)
            .into_any_element()
    }

    fn switch(
        &self,
        first: bool,
        setting: &'static str,
        name: SharedString,
        tip: SharedString,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let value = self.state.read(cx).store.setting(setting).as_bool();
        let control = Switch::new(setting)
            .checked(value == Some(true))
            .disabled(value.is_none())
            .accessibility_label(name.clone())
            .on_click(cx.listener(move |this, on: &bool, _, cx| {
                let on = *on;
                this.act(cx, |store| store.set(setting, json!(on)));
            }));
        Self::setting_row(first, name, tip, control, cx)
    }

    fn choice(
        &self,
        first: bool,
        setting: &'static str,
        unit: &'static str,
        offered: &[i64],
        texts: (SharedString, SharedString),
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let (name, tip) = texts;
        let current = self.state.read(cx).store.setting(setting).as_i64();
        let all = choices(offered, current);
        let shown = current.map(|n| tn(unit, n)).unwrap_or_default();
        let this = cx.entity().downgrade();
        let control = Button::new(setting)
            .outline()
            .label(shown.clone())
            .accessibility_label(format!("{name}: {shown}"))
            .dropdown_caret(true)
            .disabled(current.is_none())
            .dropdown_menu(move |menu, _, _| {
                all.iter().fold(menu, |menu, n| {
                    let (n, this) = (*n, this.clone());
                    menu.item(PopupMenuItem::new(tn(unit, n)).checked(current == Some(n)).on_click(move |_, _, cx| {
                        let _ = this.update(cx, |this, cx| {
                            if current != Some(n) {
                                this.act(cx, |store| store.set(setting, json!(n)));
                            }
                        });
                    }))
                })
            });
        Self::setting_row(first, name, tip, control, cx)
    }

    fn set_theme(&mut self, theme: ThemePreference, cx: &mut Context<Self>) {
        // Quem observa o arquivo aplica o tema, aqui e nos outros processos.
        match self.services.prefs.set_theme(theme) {
            Ok(()) => self.theme = theme,
            Err(e) => eprintln!("omapasswd-next: não consegui gravar o tema: {e}"),
        }
        cx.notify();
    }

    pub(super) fn settings_page(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let this = cx.entity().downgrade();
        let themes = segmented(
            &["theme-system", "theme-light", "theme-dark"],
            vec![t("settings.theme_system"), t("settings.theme_light"), t("settings.theme_dark")],
            THEMES.iter().position(|theme| *theme == self.theme),
            cx,
            move |at, _, cx| {
                let _ = this.update(cx, |this, cx| this.set_theme(THEMES[at], cx));
            },
        );
        let appearance = vec![Self::setting_row(true, t("settings.theme"), t("settings.theme_tip"), themes, cx)];

        let security = vec![
            self.choice(
                true,
                "auto_lock_minutes",
                "settings.minutes",
                &[5, 10, 30],
                (t("settings.auto_lock"), t("settings.auto_lock_tip")),
                cx,
            ),
            self.switch(false, "quick_unlock", t("settings.quick_unlock"), t("settings.quick_unlock_tip"), cx),
            self.choice(
                false,
                "clipboard_clear_secs",
                "settings.seconds",
                &[15, 30, 60],
                (t("settings.clipboard"), t("settings.clipboard_tip")),
                cx,
            ),
            self.switch(false, "breach_check", t("settings.breach_check"), t("settings.breach_check_tip"), cx),
        ];

        let owner = self.state.read(cx).store.setting("background_app").as_str().map(str::to_owned);
        let this = cx.entity().downgrade();
        let apps = ["current", "next"];
        let background = segmented(
            &["background-current", "background-next"],
            vec![t("settings.background_current"), t("settings.background_next")],
            apps.iter().position(|app| Some(*app) == owner.as_deref()),
            cx,
            move |at, _, cx| {
                let _ = this.update(cx, |this, cx| {
                    let chosen = Value::from(apps[at]);
                    if this.state.read(cx).store.setting("background_app") != &chosen {
                        this.act(cx, |store| store.set("background_app", chosen));
                    }
                });
            },
        );
        let autostart = Switch::new("autostart")
            .checked(self.autostart)
            .accessibility_label(t("settings.autostart"))
            .on_click(cx.listener(|this, on: &bool, _, cx| {
                if let Err(e) = this.services.autostart.set_enabled(*on) {
                    eprintln!("omapasswd-next: não consegui mudar o início com a sessão: {e}");
                }
                this.autostart = this.services.autostart.enabled();
                cx.notify();
            }));
        let system = vec![
            Self::setting_row(true, t("settings.background"), t("settings.background_tip"), background, cx),
            self.switch(false, "tray", t("settings.tray"), t("settings.tray_tip"), cx),
            Self::setting_row(false, t("settings.autostart"), t("settings.autostart_tip"), autostart, cx),
            self.switch(false, "lan_compare", t("settings.lan_compare"), t("settings.lan_compare_tip"), cx),
        ];

        // O que só o app atual configura.
        let elsewhere: Vec<AnyElement> = [
            ("more-devices", "settings.devices"),
            ("more-keys", "settings.security_keys"),
            ("more-accounts", "settings.accounts"),
            ("more-vaults", "settings.vaults"),
            ("more-members", "settings.members"),
        ]
        .into_iter()
        .enumerate()
        .map(|(at, (id, name))| {
            let open = Button::new(id)
                .outline()
                .label(t("app.open_current"))
                .accessibility_label(format!("{}: {}", t(name), t("app.open_current")))
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.open_dialog(Dialog::CurrentApp(t(name), None), window, cx);
                }));
            row(at == 0, cx)
                .child(div().flex_1().font_weight(FontWeight::MEDIUM).child(t(name)))
                .child(open)
                .into_any_element()
        })
        .collect();

        let section = |id: &'static str, name: &'static str, rows: Vec<AnyElement>, cx: &Context<Self>| {
            div()
                .flex()
                .flex_col()
                .flex_none()
                .gap_2()
                .child(heading(id, t(name), px(14.)))
                .child(card(cx).children(rows))
        };
        div()
            .id("settings")
            .test_support()
            .flex_1()
            .min_w_0()
            .overflow_y_scroll()
            .px(px(32.))
            .py(px(24.))
            .child(
                div()
                    .max_w(px(720.))
                    .flex()
                    .flex_col()
                    .gap_5()
                    .child(heading("page-title", t("settings.title"), px(22.)))
                    .child(section("settings-appearance", "settings.appearance", appearance, cx))
                    .child(section("settings-security", "settings.security", security, cx))
                    .child(section("settings-system", "settings.system", system, cx))
                    .child(section("settings-more", "settings.more", elsewhere, cx))
                    .child(
                        label("settings-shared", t("settings.shared"))
                            .text_size(px(13.))
                            .text_color(cx.theme().muted_foreground),
                    ),
            )
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::choices;

    #[test]
    fn an_unlisted_value_is_offered_as_it_is() {
        assert_eq!(choices(&[5, 10, 30], Some(17)), [5, 10, 17, 30]);
        assert_eq!(choices(&[5, 10, 30], Some(10)), [5, 10, 30]);
        assert_eq!(choices(&[5, 10, 30], None), [5, 10, 30]);
    }
}
