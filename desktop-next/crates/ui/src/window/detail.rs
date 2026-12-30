//! O item à vista, com os segredos ocultos até o usuário pedir.

use gpui_kit::base::TestSupportExt;
use gpui_kit::component::ActiveTheme;
use gpui_kit::component::button::{Button, ButtonVariants};
use gpui_kit::component::progress::ProgressCircle;
use gpui_kit::component::{Icon, Sizable};
use gpui_kit::prelude::*;
use gpui_kit::{AnyElement, Context, Hsla, Role, SharedString, Window, div, px, relative};
use serde_json::Value;

use super::MainWindow;
use super::dialogs::Dialog;
use super::parts::{card, empty, heading, icon, icon_button, label, row};
use crate::fields::{self, Field, Shape};
use crate::i18n::{t, tf, tn};
use crate::icons;
use crate::quick::{key, tile};
use crate::store::{Group, Intent, ItemKey, Store, unix_now};

const HIDDEN: &str = "••••••••••••";

/// Uma linha do cartão de campos.
struct Line {
    path: String,
    label: SharedString,
    /// Nome do campo para o daemon copiar; vazio, sem botão.
    copy: String,
    secret: bool,
    value: String,
    keys: Option<&'static str>,
}

fn lines(item: &Value) -> Vec<Line> {
    let kind = fields::text(item, "/data/type");
    let mut out = Vec::new();
    for field in fields::of(kind) {
        let value = fields::text(item, field.path);
        if value.is_empty() {
            continue;
        }
        out.push(line(field, value));
        // Os outros sites do login vêm depois do primeiro.
        if field.path == fields::SITE {
            let urls = item["data"]["urls"].as_array().into_iter().flatten().enumerate().skip(1);
            out.extend(urls.filter_map(|(at, url)| {
                Some(Line {
                    path: format!("/data/urls/{at}/url"),
                    value: url["url"].as_str()?.to_owned(),
                    copy: format!("url.{at}"),
                    ..line(field, "")
                })
            }));
        }
    }
    // Antes das notas, que ficam por último.
    let at = out.iter().position(|l| l.path == fields::NOTES.path).unwrap_or(out.len());
    let custom = item["fields"].as_array().into_iter().flatten().enumerate().filter_map(|(n, f)| {
        let value = f["value"].as_str().filter(|v| !v.is_empty())?;
        Some(Line {
            path: format!("/fields/{n}/value"),
            label: f["label"].as_str().unwrap_or_default().to_owned().into(),
            copy: f["id"].as_str().unwrap_or_default().to_owned(),
            secret: f["kind"] == "hidden",
            value: value.to_owned(),
            keys: None,
        })
    });
    let mut rest = out.split_off(at);
    out.extend(custom);
    out.append(&mut rest);
    out
}

fn line(field: &Field, value: &str) -> Line {
    let value = match field.shape {
        Shape::Security => fields::SECURITY
            .iter()
            .find(|(v, _)| *v == value)
            .map_or_else(|| value.to_owned(), |(_, label)| t(label).to_string()),
        _ => value.to_owned(),
    };
    Line {
        path: field.path.into(),
        label: t(field.label),
        copy: field.copy.into(),
        secret: field.secret,
        value,
        keys: match field.path {
            "/data/username" => Some("Ctrl ⇧ C"),
            fields::PASSWORD => Some("Ctrl C"),
            fields::TOTP => Some("Ctrl Alt C"),
            _ => None,
        },
    }
}

/// O rótulo dentro da frase do botão: "Copiar senha".
fn in_sentence(label: &str) -> String {
    let mut chars = label.chars();
    match (chars.next(), chars.next()) {
        // Uma sigla (CPF, PIN) fica como está.
        (Some(first), Some(second)) if second.is_lowercase() => {
            first.to_lowercase().chain(label.chars().skip(1)).collect()
        }
        _ => label.to_owned(),
    }
}

/// "057547" vira "057 547".
fn grouped(code: &str) -> String {
    let half = code.len().div_ceil(2);
    if code.len() < 6 || !code.is_ascii() { code.to_owned() } else { format!("{} {}", &code[..half], &code[half..]) }
}

impl MainWindow {
    pub(super) fn detail_pane(&self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let store = &self.state.read(cx).store;
        let body = if let Some((_, editor)) = &self.editor {
            editor.clone().into_any_element()
        } else if store.selected.is_none() {
            empty("detail-empty", t("detail.empty"), cx).into_any_element()
        } else if store.detail.is_none() {
            div().flex_1().into_any_element()
        } else {
            self.detail(window, cx)
        };
        let hint = |keys: &'static str, text: SharedString| {
            div().flex().items_center().gap_2().child(key(keys, cx)).child(text)
        };
        div()
            .flex_1()
            .min_w_0()
            .flex()
            .flex_col()
            .child(body)
            .child(
                div()
                    .flex()
                    .flex_none()
                    .items_center()
                    .justify_end()
                    .gap_4()
                    .h(px(40.))
                    .px_5()
                    .border_t_1()
                    .border_color(cx.theme().border)
                    .text_size(px(13.))
                    .text_color(cx.theme().muted_foreground)
                    .child(hint("?", t("detail.shortcuts")))
                    .child(hint("Ctrl L", t("detail.lock"))),
            )
            .into_any_element()
    }

    fn detail(&self, _: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let store = &self.state.read(cx).store;
        let (Some(detail), Some(at)) = (&store.detail, store.selected.clone()) else {
            return div().into_any_element();
        };
        let item = &detail.0["item"];
        let kind = fields::text(item, "/data/type").to_owned();
        let title = fields::text(item, fields::TITLE).to_owned();
        let favorite = item["favorite"] == true;
        let writable = store.can_write(&at.vault);
        let vault = store.vault_name(&at.vault);
        let meta = tf("detail.meta", &[("kind", &t(fields::kind_label(&kind))), ("vault", vault)]);
        let all = lines(item);
        let codes = item["data"]["recovery_codes"].as_array().filter(|c| !c.is_empty());
        let codes = codes.map(|c| (c.iter().filter(|c| c["used"] != true).count(), c.len()));
        let attachments = item["attachments"].as_array().map_or(0, Vec::len);
        let pending = detail.0["pending"] == true;
        let icon_tile = tile(&kind, &title, fields::text(item, fields::SITE), px(48.), cx);
        let (alerts, clear) = self.alerts(&at, writable, cx);
        let last = all.len();
        let rows: Vec<AnyElement> = all.into_iter().enumerate().map(|(n, l)| self.field_row(n, l, cx)).collect();

        let actions = div().flex().flex_none().items_center().gap_2().when(writable, |actions| {
            let star = if favorite { ("star-filled", "detail.unfavorite") } else { ("star", "detail.favorite") };
            actions
                .child(
                    icon_button("favorite", star.0, t(star.1))
                        .toggled(favorite)
                        .on_click(cx.listener(|this, _, _, cx| this.act(cx, Store::toggle_favorite))),
                )
                .child(
                    icon_button("trash", "trash", t("detail.trash"))
                        .on_click(cx.listener(|this, _, _, cx| this.act(cx, Store::trash))),
                )
                .child(
                    Button::new("edit")
                        .outline()
                        .icon(Icon::empty().path(icons::path("pencil")))
                        .label(t("detail.edit"))
                        .on_click(cx.listener(move |this, _, window, cx| {
                            if fields::editable(&kind) {
                                this.act(cx, Store::start_edit);
                            } else {
                                this.open_dialog(Dialog::CurrentApp(t("detail.edit_elsewhere"), None), window, cx);
                            }
                        })),
                )
        });
        let header = div()
            .flex()
            .items_center()
            .gap_4()
            .child(icon_tile)
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(heading("detail-title", title.into(), px(22.)).truncate())
                    .child(label("detail-meta", meta).truncate().text_color(cx.theme().muted_foreground)),
            )
            .child(actions);
        div()
            .id("detail")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .px(px(32.))
            .py(px(24.))
            .flex()
            .flex_col()
            .gap_5()
            .child(header)
            .children(alerts)
            .when(last > 0, |pane| pane.child(card(cx).children(rows)))
            .children(clear)
            .children(codes.map(|(left, all)| {
                let text = tf("detail.recovery_codes", &[("left", &left.to_string()), ("all", &all.to_string())]);
                self.elsewhere_row("recovery-codes", "key-round", text, t("detail.recovery_codes_title"), cx)
            }))
            .when(attachments > 0, |pane| {
                let text = tn("detail.attachments", attachments as i64);
                pane.child(self.elsewhere_row("attachments", "paperclip", text, t("detail.attachments_title"), cx))
            })
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_4()
                    .when(pending, |foot| {
                        foot.child(
                            label("detail-pending", t("detail.pending"))
                                .flex_1()
                                .text_color(cx.theme().muted_foreground),
                        )
                    })
                    .child(Button::new("history").ghost().small().label(t("detail.history")).on_click(cx.listener(
                        |this, _, window, cx| {
                            this.open_dialog(Dialog::CurrentApp(t("detail.history"), None), window, cx);
                        },
                    ))),
            )
            .into_any_element()
    }

    /// Algo que este app conta, mas só o atual mostra.
    fn elsewhere_row(
        &self,
        id: &'static str,
        name: &str,
        text: SharedString,
        function: SharedString,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        card(cx)
            .child(
                row(true, cx)
                    .child(icon(name, px(16.), cx.theme().muted_foreground))
                    .child(label(id, text).flex_1().min_w_0())
                    .child(
                        Button::new(SharedString::from(format!("{id}-open")))
                            .ghost()
                            .label(t("detail.see_elsewhere"))
                            .on_click(cx.listener(move |this, _, window, cx| {
                                this.open_dialog(Dialog::CurrentApp(function.clone(), None), window, cx);
                            })),
                    ),
            )
            .into_any_element()
    }

    /// O que a Watchtower diz do item: os alertas, ou que não há nenhum.
    fn alerts(&self, at: &ItemKey, writable: bool, cx: &mut Context<Self>) -> (Vec<AnyElement>, Option<AnyElement>) {
        let store = &self.state.read(cx).store;
        let Some(watchtower) = &store.watchtower else { return (Vec::new(), None) };
        let has_password = store.detail.as_ref().is_some_and(|d| !d.0["strength"].is_null());
        if !has_password {
            return (Vec::new(), None);
        }
        let found: Vec<(&'static str, &'static str, Hsla)> = [
            (Group::Breached, "alert-breached", "detail.breached", cx.theme().danger),
            (Group::Reused, "alert-reused", "detail.reused", cx.theme().warning),
            (Group::Weak, "alert-weak", "detail.weak", cx.theme().warning),
            (Group::No2fa, "alert-no2fa", "detail.no_2fa", cx.theme().info),
        ]
        .into_iter()
        .filter(|(group, ..)| watchtower.has(*group, at))
        .map(|(_, id, text, color)| (id, text, color))
        .collect();
        if found.is_empty() {
            let clear = div()
                .flex()
                .items_center()
                .gap_2()
                .text_color(cx.theme().muted_foreground)
                .child(icon("shield-check", px(16.), cx.theme().success))
                .child(label("alert-none", t("detail.no_problem")))
                .into_any_element();
            return (Vec::new(), Some(clear));
        }
        let at = at.clone();
        let alerts = found
            .into_iter()
            .map(|(id, text, color)| {
                let key = at.clone();
                let change = writable && id != "alert-no2fa";
                card(cx)
                    .id(id)
                    .test_support()
                    .role(Role::Status)
                    .aria_label(t(text))
                    .border_color(color)
                    .child(
                        row(true, cx)
                            .text_color(color)
                            .child(icon("triangle-alert", px(18.), color))
                            .child(div().flex_1().min_w_0().child(t(text)))
                            .children(change.then(|| {
                                Button::new(SharedString::from(format!("{id}-change")))
                                    .outline()
                                    .label(t("detail.change_password"))
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.act(cx, |store| store.request(Intent::Edit(key.clone())));
                                    }))
                            })),
                    )
                    .into_any_element()
            })
            .collect();
        (alerts, None)
    }

    fn field_row(&self, n: usize, line: Line, cx: &mut Context<Self>) -> AnyElement {
        let store = &self.state.read(cx).store;
        let is_totp = line.path == fields::TOTP;
        let shown = store.secret(&line.path).and_then(Value::as_str).map(str::to_owned);
        let hidden = line.secret && shown.is_none() && !is_totp;
        let name = in_sentence(&line.label);
        let mut end: Vec<AnyElement> = Vec::new();
        let value = if is_totp {
            let now = unix_now();
            let code = store
                .totp
                .as_ref()
                .map(|t| (grouped(t.code.0.as_str().unwrap_or_default()), t.remaining(now), t.period));
            let text = match code {
                Some((text, left, period)) => {
                    let percent = left as f32 * 100. / period.max(1) as f32;
                    let ring = ProgressCircle::new("totp-ring")
                        .value(percent)
                        .color(cx.theme().foreground)
                        .size(px(20.))
                        .accessibility_label(t("detail.totp_time"));
                    end.push(ring.into_any_element());
                    end.push(label("totp-left", format!("{left}s")).w(px(32.)).text_size(px(13.)).into_any_element());
                    text
                }
                None => "—".to_owned(),
            };
            label("field-totp", text).text_size(px(20.)).into_any_element()
        } else {
            let text = if hidden { HIDDEN.to_owned() } else { shown.unwrap_or(line.value) };
            // O leitor de tela sabe que há um segredo, e não qual.
            let spoken = if hidden { t("detail.hidden") } else { text.clone().into() };
            div()
                .id(SharedString::from(format!("field{}", line.path.replace('/', "-"))))
                .test_support()
                .role(Role::Label)
                .aria_label(spoken)
                .child(text)
                .into_any_element()
        };
        if line.secret && !is_totp {
            let (icon, text) = if hidden { ("eye", "detail.show") } else { ("eye-off", "detail.hide") };
            let path = line.path.clone();
            end.push(
                icon_button(("reveal", n), icon, tf(text, &[("field", &name)]))
                    .on_click(cx.listener(move |this, _, _, cx| this.act(cx, |store| store.toggle_secret(&path))))
                    .into_any_element(),
            );
        }
        end.extend(line.keys.map(|keys| key(keys, cx).into_any_element()));
        if !line.copy.is_empty() {
            let (field, label) = (line.copy, line.label.clone());
            end.push(
                icon_button(("copy", n), "copy", tf("detail.copy", &[("field", &name)]))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.act(cx, |store| store.copy_value(&field, label.to_string()));
                    }))
                    .into_any_element(),
            );
        }
        let meter = (line.path == fields::PASSWORD).then(|| self.meter(cx)).flatten();
        row(n == 0, cx)
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(div().text_size(px(13.)).text_color(cx.theme().muted_foreground).child(line.label))
                    .child(value)
                    .children(meter),
            )
            .children(end)
            .into_any_element()
    }

    /// "Forte · 24 caracteres", com a barra.
    fn meter(&self, cx: &Context<Self>) -> Option<AnyElement> {
        let detail = &self.state.read(cx).store.detail.as_ref()?.0;
        let (score, length) = (detail["strength"].as_i64()?, detail["password_length"].as_i64()?);
        Some(strength(score, Some(length), cx))
    }
}

/// A barra e o nome da força (0 a 4).
pub(super) fn strength(score: i64, length: Option<i64>, cx: &gpui_kit::App) -> AnyElement {
    let (name, color) = match score {
        0 => ("strength.very_weak", cx.theme().danger),
        1 => ("strength.weak", cx.theme().danger),
        2 => ("strength.fair", cx.theme().warning),
        3 => ("strength.good", cx.theme().success),
        _ => ("strength.strong", cx.theme().success),
    };
    let text = match length {
        Some(n) => format!("{} · {}", t(name), tn("strength.length", n)),
        None => t(name).to_string(),
    };
    div()
        .flex()
        .items_center()
        .gap(px(10.))
        .mt(px(6.))
        .text_size(px(13.))
        .text_color(cx.theme().muted_foreground)
        .child(
            div()
                .w(px(120.))
                .h(px(4.))
                .rounded_full()
                .bg(cx.theme().muted)
                .child(div().h_full().rounded_full().bg(color).w(relative((score as f32 + 1.) / 5.))),
        )
        .child(label("strength", text))
        .into_any_element()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn labels_fit_inside_a_sentence() {
        assert_eq!(in_sentence("Senha"), "senha");
        assert_eq!(in_sentence("CPF"), "CPF");
        assert_eq!(in_sentence("Órgão"), "órgão");
        assert_eq!(grouped("057547"), "057 547");
        assert_eq!(grouped("12345678"), "1234 5678");
    }
}
