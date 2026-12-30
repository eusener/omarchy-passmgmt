//! O formulário de criar e editar. Cada tecla vai para a edição do estado, que
//! continua inteira se a janela fechar.

use gpui_kit::base::TestSupportExt;
use gpui_kit::component::button::{Button, ButtonVariants};
use gpui_kit::component::input::{Input, InputEvent, InputState, Textarea, TextareaState};
use gpui_kit::component::{ActiveTheme, Disableable, Icon};
use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, Context, Entity, EventEmitter, FontWeight, Role, SharedString, Subscription, Window, div, px,
};
use omapasswd_proto::ipc::codes;
use serde_json::json;

use super::parts::{card, heading, label, row, segmented};
use crate::fields::{self, Field, Shape};
use crate::i18n::{t, tf};
use crate::icons;
use crate::panel::notice;
use crate::quick::tile;
use crate::state::AppState;
use crate::store::{Call, Intent, Problem, Store};

pub enum EditorEvent {
    /// O gerador foi pedido para a senha.
    Generate,
}

enum Control {
    Line(Entity<InputState>),
    Area(Entity<TextareaState>),
    Security,
}

pub struct Editor {
    state: Entity<AppState>,
    title: Entity<InputState>,
    controls: Vec<(Field, Control)>,
    _subscriptions: Vec<Subscription>,
}

impl EventEmitter<EditorEvent> for Editor {}

impl Editor {
    pub fn new(state: Entity<AppState>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let (title, form) = {
            let store = &state.read(cx).store;
            let edit = store.edit.as_ref();
            let form = edit.map(|e| fields::form(&e.original.0)).unwrap_or_default();
            let value = |path: &str| edit.map(|e| e.value(path).to_owned()).unwrap_or_default();
            (value(fields::TITLE), form.into_iter().map(|f| (f, value(f.path))).collect::<Vec<_>>())
        };
        let mut subscriptions = vec![cx.observe(&state, |_, _, cx| cx.notify())];
        let mut line =
            |path: &'static str, shape: Shape, secret: bool, value: String, cx: &mut Context<Self>| {
                let input = cx.new(|cx| InputState::new(window, cx).masked(secret));
                input.update(cx, |input, cx| input.set_value(value, window, cx));
                subscriptions.push(cx.subscribe_in(&input, window, move |this: &mut Self, input, event, _, cx| {
                    match event {
                        InputEvent::Change => {
                            let mut text = input.read(cx).value().to_string();
                            if shape == Shape::Digits {
                                text.retain(|c| c.is_ascii_digit());
                            }
                            this.change(path, text, cx);
                        }
                        InputEvent::PressEnter { .. } => this.act(cx, Store::save),
                        _ => {}
                    }
                }));
                input
            };
        let title = line(fields::TITLE, Shape::Text, false, title, cx);
        let mut controls = Vec::new();
        let mut areas = Vec::new();
        for (field, value) in form {
            let control = match field.shape {
                Shape::Notes => {
                    areas.push((controls.len(), field, value));
                    continue;
                }
                Shape::Security => Control::Security,
                shape => Control::Line(line(field.path, shape, field.secret, value, cx)),
            };
            controls.push((field, control));
        }
        for (at, field, value) in areas {
            let area = cx.new(|cx| TextareaState::new(window, cx).auto_grow(1, 12));
            area.update(cx, |area, cx| area.set_value(value, window, cx));
            subscriptions.push(cx.subscribe_in(&area, window, move |this, area, event: &InputEvent, _, cx| {
                if matches!(event, InputEvent::Change) {
                    let text = area.read(cx).value().to_string();
                    this.change(field.path, text, cx);
                }
            }));
            controls.insert(at, (field, Control::Area(area)));
        }
        title.update(cx, |title, cx| title.focus(window, cx));
        Self { state, title, controls, _subscriptions: subscriptions }
    }

    fn act(&self, cx: &mut Context<Self>, change: impl FnOnce(&mut Store) -> Vec<Call>) {
        self.state.update(cx, |state, cx| state.act(cx, change));
    }

    fn change(&self, path: &'static str, value: String, cx: &mut Context<Self>) {
        self.act(cx, |store| {
            store.change(path, json!(value));
            Vec::new()
        });
    }

    /// Põe a senha gerada no campo.
    pub fn use_password(&self, password: String, window: &mut Window, cx: &mut Context<Self>) {
        for (field, control) in &self.controls {
            if let (fields::PASSWORD, Control::Line(input)) = (field.path, control) {
                input.update(cx, |input, cx| {
                    input.set_value(password.clone(), window, cx);
                    input.focus(window, cx);
                });
                self.change(fields::PASSWORD, password, cx);
                return;
            }
        }
    }

    fn field(&self, field: &Field, control: &Control, saving: bool, cx: &mut Context<Self>) -> AnyElement {
        let id = SharedString::from(format!("edit{}", field.path.replace('/', "-")));
        // Aqui vai o segredo que gera o código, e não o código.
        let name = t(if field.path == fields::TOTP { "edit.totp" } else { field.label });
        let input = match control {
            Control::Line(state) => Input::new(state)
                .id(id)
                .aria_label(name.clone())
                .disabled(saving)
                .when(field.secret, |i| i.mask_toggle())
                .into_any_element(),
            Control::Area(state) => {
                let area = Textarea::new(state).aria_label(name.clone()).disabled(saving);
                div().id(id).test_support().child(area).into_any_element()
            }
            Control::Security => {
                let chosen = self.state.read(cx).store.edit.as_ref().map(|e| e.value(field.path).to_owned());
                let at = fields::SECURITY.iter().position(|(v, _)| Some(*v) == chosen.as_deref());
                let this = cx.entity().downgrade();
                let path = field.path;
                segmented(
                    &["security-wpa2", "security-wpa3", "security-open"],
                    fields::SECURITY.iter().map(|(_, label)| t(label)).collect(),
                    at,
                    cx,
                    move |at, _, cx| {
                        let _ = this.update(cx, |this, cx| this.change(path, fields::SECURITY[at].0.into(), cx));
                    },
                )
                .self_start()
                .into_any_element()
            }
        };
        let generates = field.path == fields::PASSWORD;
        div()
            .flex()
            .flex_col()
            .gap_1p5()
            .child(div().font_weight(FontWeight::MEDIUM).child(name))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(div().flex_1().min_w_0().flex().flex_col().child(input))
                    .children(generates.then(|| {
                        Button::new("generate")
                            .outline()
                            .icon(Icon::empty().path(icons::path("dices")))
                            .label(t("edit.generate"))
                            .disabled(saving)
                            .on_click(cx.listener(|_, _, _, cx| cx.emit(EditorEvent::Generate)))
                    })),
            )
            .into_any_element()
    }

    /// Por que ainda não foi gravado, e o que dá para fazer.
    fn problem(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let edit = self.state.read(cx).store.edit.as_ref()?;
        let button =
            |id: &'static str, text: SharedString, act: fn(&mut Store) -> Vec<Call>, cx: &mut Context<Self>| {
                Button::new(id).outline().label(text).on_click(cx.listener(move |this, _, _, cx| this.act(cx, act)))
            };
        let (text, color, actions) = match edit.problem.as_ref()? {
            Problem::NoTitle => (t("edit.no_title"), cx.theme().danger, vec![]),
            Problem::Refused(e) if e.code == codes::DENIED => (t("edit.read_only"), cx.theme().danger, vec![]),
            Problem::Refused(e) => (tf("edit.failed", &[("reason", &e.message)]), cx.theme().danger, vec![]),
            Problem::Changed(_) => (
                t("edit.changed"),
                cx.theme().warning,
                vec![
                    button("see-theirs", t("edit.see_theirs"), Store::drop_edit, cx),
                    button("keep-mine", t("edit.keep_mine"), Store::keep_mine, cx),
                ],
            ),
            Problem::Gone => (
                t("edit.gone"),
                cx.theme().warning,
                vec![
                    button("drop-edit", t("discard.discard"), Store::drop_edit, cx),
                    button("save-as-new", t("edit.save_as_new"), Store::save_as_new, cx),
                ],
            ),
        };
        Some(
            card(cx)
                .border_color(color)
                .child(
                    row(true, cx)
                        .flex_wrap()
                        .child(div().flex_1().min_w(px(240.)).child(notice("edit-problem", text, color)))
                        .children(actions),
                )
                .into_any_element(),
        )
    }
}

impl Render for Editor {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let store = &self.state.read(cx).store;
        let Some(edit) = &store.edit else { return div().into_any_element() };
        let (saving, blocked) = (edit.saving, matches!(edit.problem, Some(Problem::Changed(_) | Problem::Gone)));
        let kind = edit.kind().to_owned();
        let title = edit.value(fields::TITLE).to_owned();
        let shown: SharedString = if title.is_empty() { t("edit.new") } else { title.clone().into() };
        let vault = store.vault_name(&edit.vault);
        let meta = tf("detail.meta", &[("kind", &t(fields::kind_label(&kind))), ("vault", vault)]);
        let site = edit.value(fields::SITE).to_owned();
        let problem = self.problem(cx);
        let header = div()
            .flex()
            .items_center()
            .gap_4()
            .child(tile(&kind, &title, &site, px(48.), cx))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(heading("edit-heading", shown, px(22.)).truncate())
                    .child(label("edit-meta", meta).truncate().text_color(cx.theme().muted_foreground)),
            )
            .child(
                Button::new("cancel-edit")
                    .ghost()
                    .label(t("prompt.cancel"))
                    .disabled(saving)
                    .on_click(cx.listener(|this, _, _, cx| this.act(cx, |store| store.request(Intent::Close)))),
            )
            .child(
                Button::new("save")
                    .primary()
                    .label(t(if saving { "edit.saving" } else { "edit.save" }))
                    .disabled(saving || blocked)
                    .on_click(cx.listener(|this, _, _, cx| this.act(cx, Store::save))),
            );
        let title_row = div()
            .flex()
            .flex_col()
            .gap_1p5()
            .child(div().font_weight(FontWeight::MEDIUM).child(t("field.title")))
            .child(Input::new(&self.title).id("edit-title").aria_label(t("field.title")).disabled(saving));
        let rows: Vec<AnyElement> =
            self.controls.iter().map(|(field, control)| self.field(field, control, saving, cx)).collect();
        div()
            .id("editor")
            .test_support()
            .role(Role::Form)
            .aria_label(t("detail.edit"))
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .px(px(32.))
            .py(px(24.))
            .flex()
            .flex_col()
            .gap_5()
            .child(header)
            .children(problem)
            .child(div().flex().flex_col().flex_none().gap_4().max_w(px(560.)).child(title_row).children(rows))
            .into_any_element()
    }
}
