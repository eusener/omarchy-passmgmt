//! A janela principal: desbloqueio, cofre em três colunas, Watchtower e
//! Configurações. O estado fica no [`AppState`], e a janela pode ser fechada e
//! aberta de novo sem perder nada (D4).

mod detail;
mod dialogs;
mod editor;
mod generator;
mod list;
mod parts;
mod settings;
mod sidebar;
#[cfg(test)]
mod tests;
mod watchtower;

use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

use gpui_kit::base::TestSupportExt;
use gpui_kit::component::button::{Button, ButtonVariants};
use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::component::{ActiveTheme, Theme, TitleBar, WindowExt};
use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, Context, Decorations, Entity, FocusHandle, KeyDownEvent, Role, SharedString, Subscription,
    UniformListScrollHandle, Window, div, px,
};
use omapasswd_next_platform::{Autostart, Prefs, Shell, ThemePreference};

use self::dialogs::Dialog;
use self::editor::Editor;
use self::parts::{heading, icon, label};
use crate::i18n::t;
use crate::state::AppState;
use crate::store::{Call, Intent, Link, Page, Store};
use crate::theme::PANEL_RADIUS;
use crate::unlock::{Draft, UnlockForm};

pub const SIZE: (f32, f32) = (1280., 800.);
pub const MIN_SIZE: (f32, f32) = (1032., 672.);

const TOAST: Duration = Duration::from_secs(5);
/// Quanto esperar pela primeira resposta antes de dizer que o serviço está parado.
const PATIENCE: Duration = Duration::from_secs(2);

/// O que a janela pede ao sistema.
#[derive(Clone)]
pub struct Services {
    pub shell: Arc<dyn Shell>,
    pub prefs: Arc<dyn Prefs>,
    pub autostart: Arc<dyn Autostart>,
    /// Há um ícone na bandeja: fechar a janela só a esconde.
    pub in_tray: Rc<dyn Fn() -> bool>,
}

pub struct MainWindow {
    state: Entity<AppState>,
    services: Services,
    focus: FocusHandle,
    list_focus: FocusHandle,
    dialog_focus: FocusHandle,
    /// Quem tinha o teclado antes do diálogo.
    before_dialog: Option<FocusHandle>,
    form: Option<Entity<UnlockForm>>,
    search: Entity<InputState>,
    scroll: UniformListScrollHandle,
    /// O formulário da edição de mesmo número.
    editor: Option<(u32, Entity<Editor>)>,
    dialog: Option<Dialog>,
    toast: u64,
    theme: ThemePreference,
    autostart: bool,
    impatient: bool,
    was_open: bool,
    _subscriptions: Vec<Subscription>,
}

impl MainWindow {
    pub fn new(state: Entity<AppState>, services: Services, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let search = cx.new(|cx| InputState::new(window, cx).placeholder(t("list.search")));
        let query = state.read(cx).store.query.clone();
        search.update(cx, |search, cx| search.set_value(query, window, cx));
        let subscriptions = vec![
            cx.observe_in(&state, window, |this, _, window, cx| this.on_state(window, cx)),
            cx.subscribe_in(&search, window, |this, search, event: &InputEvent, window, cx| match event {
                InputEvent::Change => {
                    let text = search.read(cx).value();
                    this.act(cx, |store| store.search(&text));
                    this.reveal_cursor(cx);
                }
                InputEvent::PressEnter { .. } => this.open_at_cursor(window, cx),
                _ => {}
            }),
            // A preferência pode ter mudado noutro processo do app.
            cx.observe_global_in::<Theme>(window, |this, _, cx| {
                this.theme = this.services.prefs.theme();
                cx.notify();
            }),
        ];
        cx.spawn_in(window, async move |this, cx| {
            cx.background_executor().timer(PATIENCE).await;
            let _ = this.update(cx, |this, cx| {
                this.impatient = true;
                cx.notify();
            });
            loop {
                cx.background_executor().timer(Duration::from_secs(1)).await;
                let ticked = this.update(cx, |this, cx| {
                    if this.state.read(cx).store.totp.is_some() {
                        this.act(cx, |store| store.tick(crate::store::unix_now()));
                    }
                });
                if ticked.is_err() {
                    return; // a janela fechou
                }
            }
        })
        .detach();
        let mut this = Self {
            theme: services.prefs.theme(),
            autostart: services.autostart.enabled(),
            state,
            services,
            focus: cx.focus_handle(),
            list_focus: cx.focus_handle().tab_stop(true),
            dialog_focus: cx.focus_handle(),
            before_dialog: None,
            form: None,
            search,
            scroll: UniformListScrollHandle::new(),
            editor: None,
            dialog: None,
            toast: 0,
            impatient: false,
            was_open: false,
            _subscriptions: subscriptions,
        };
        this.focus.focus(window, cx);
        this.on_state(window, cx);
        this
    }

    fn act(&self, cx: &mut Context<Self>, change: impl FnOnce(&mut Store) -> Vec<Call>) {
        self.state.update(cx, |state, cx| state.act(cx, change));
    }

    fn on_state(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let store = &self.state.read(cx).store;
        let open = store.open();
        let locked = store.link == Link::Up
            && store.status.as_ref().is_some_and(|s| s.locked && s.accounts > 0 && s.owns_background.is_some());
        let (edit, edits) = (store.edit.is_some(), store.edits);
        let toast = store.toast.as_ref().map(|t| t.id);
        let asks = store.pending.is_some();

        if !locked {
            self.form = None;
        } else if self.form.is_none() {
            let state = self.state.clone();
            self.form = Some(cx.new(|cx| UnlockForm::new(state, None, Draft::default(), window, cx).wide()));
        }
        if self.was_open && !open {
            self.editor = None;
            self.dialog = None;
            self.before_dialog = None;
            self.search.update(cx, |search, cx| search.set_value("", window, cx));
            if self.form.is_none() {
                self.focus.focus(window, cx);
            }
        } else if open && !self.was_open {
            self.list_focus.focus(window, cx);
        }
        self.was_open = open;

        if !edit {
            if self.editor.take().is_some() {
                self.close_dialog(window, cx);
                self.list_focus.focus(window, cx);
            }
        } else if self.editor.as_ref().is_none_or(|(n, _)| *n != edits) {
            let state = self.state.clone();
            let editor = cx.new(|cx| Editor::new(state, window, cx));
            cx.subscribe_in(&editor, window, |this, _, event, window, cx| this.on_editor(event, window, cx)).detach();
            self.editor = Some((edits, editor));
        }
        match (&self.dialog, asks) {
            (Some(Dialog::Discard), false) => self.close_dialog(window, cx),
            (Some(Dialog::Discard), true) | (_, false) => {}
            (_, true) => self.open_dialog(Dialog::Discard, window, cx),
        }

        if let Some(id) = toast.filter(|id| *id != self.toast) {
            self.toast = id;
            let state = self.state.clone();
            cx.spawn(async move |_, cx| {
                cx.background_executor().timer(TOAST).await;
                state.update(cx, |state, cx| {
                    state.store.dismiss_toast(id);
                    cx.notify();
                });
            })
            .detach();
        }
        cx.notify();
    }

    /// Fechar a janela perderia a edição? Então pergunta e não fecha.
    pub fn may_close(&self, cx: &mut Context<Self>) -> bool {
        if (self.services.in_tray)() {
            return true; // a edição fica no estado
        }
        self.act(cx, |store| store.request(Intent::Quit));
        self.state.read(cx).store.pending.is_none()
    }

    fn on_key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let key = event.keystroke.key.as_str();
        let m = event.keystroke.modifiers;
        if self.dialog.is_some() {
            if key == "escape" {
                self.dismiss(window, cx);
                cx.stop_propagation();
            }
            return;
        }
        let store = &self.state.read(cx).store;
        if !store.open() {
            return;
        }
        let (editing, viewing) =
            (store.edit.is_some(), store.page == Page::Items && store.edit.is_none() && store.selected.is_some());
        match key {
            "f" if m.control => self.focus_search(window, cx),
            "n" if m.control => self.open_dialog(Dialog::New, window, cx),
            "l" if m.control => self.act(cx, Store::lock),
            "s" if m.control && editing => self.act(cx, Store::save),
            // Com texto selecionado, o campo já copiou, e a tecla não chega aqui.
            "c" if m.control && viewing => {
                let (field, label) = match (m.shift, m.alt) {
                    (true, _) => ("username", t("field.username")),
                    (_, true) => ("totp", t("field.totp")),
                    _ => ("password", t("field.password")),
                };
                self.act(cx, |store| store.copy_value(field, label.to_string()));
            }
            "escape" if editing => self.act(cx, |store| store.request(Intent::Close)),
            _ if event.keystroke.key_char.as_deref().unwrap_or(key) == "?" && !window.has_focused_input(cx) => {
                self.open_dialog(Dialog::Shortcuts, window, cx);
            }
            _ => return,
        }
        cx.stop_propagation();
    }

    fn focus_search(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.act(cx, |store| {
            store.page = Page::Items;
            Vec::new()
        });
        self.search.update(cx, |search, cx| {
            search.focus(window, cx);
            search.select_all(window, cx);
        });
    }

    /// Uma tela que não é a do cofre: diz o que falta e o que fazer.
    fn message(
        &self,
        name: &str,
        title: SharedString,
        body: SharedString,
        action: Option<Button>,
        cx: &Context<Self>,
    ) -> AnyElement {
        div()
            .flex_1()
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap_3()
            .p_8()
            .bg(cx.theme().sidebar)
            .child(icon(name, px(32.), cx.theme().muted_foreground))
            .child(heading("message-title", title, px(18.)))
            .child(label("message-body", body).max_w(px(460.)).text_center().text_color(cx.theme().muted_foreground))
            .children(action)
            .into_any_element()
    }

    fn current_app_button(&self, cx: &mut Context<Self>) -> Button {
        Button::new("open-current")
            .primary()
            .label(t("app.open_current"))
            .on_click(cx.listener(|this, _, window, cx| this.open_current_app(window, cx)))
    }

    fn locked(&self, form: Entity<UnlockForm>, cx: &mut Context<Self>) -> AnyElement {
        let accounts = &self.state.read(cx).store.accounts;
        let account = accounts.first().map(|(email, server)| {
            let server = server.split("://").last().unwrap_or(server).trim_end_matches('/').to_owned();
            let text = div().flex_1().min_w_0().child(label("account-email", email.clone()).truncate()).child(
                label("account-server", server).truncate().text_size(px(13.)).text_color(cx.theme().muted_foreground),
            );
            div()
                .flex()
                .items_center()
                .gap_3()
                .child(
                    div()
                        .flex()
                        .flex_none()
                        .items_center()
                        .justify_center()
                        .size(px(36.))
                        .rounded_full()
                        .bg(cx.theme().muted)
                        .child(icon("user", px(18.), cx.theme().foreground)),
                )
                .child(text)
        });
        div()
            .flex_1()
            .flex()
            .items_center()
            .justify_center()
            .bg(cx.theme().sidebar)
            .child(
                parts::card(cx)
                    .w(px(436.))
                    .rounded(PANEL_RADIUS)
                    .p(px(28.))
                    .gap(px(18.))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap_1()
                            .child(heading("locked-title", t("unlock.locked"), px(20.)))
                            .child(
                                label("locked-body", t("unlock.enter_password"))
                                    .text_color(cx.theme().muted_foreground),
                            ),
                    )
                    .children(account)
                    .child(form),
            )
            .into_any_element()
    }

    fn content(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let store = &self.state.read(cx).store;
        let (link, page, status) = (store.link, store.page, store.status.clone());
        if let Some(form) = self.form.clone() {
            return self.locked(form, cx);
        }
        let Some(status) = status.filter(|_| link == Link::Up) else {
            if link == Link::Down || self.impatient {
                let action = Button::new("start-service").outline().label(t("service.start")).on_click(cx.listener(
                    |this, _, _, cx| {
                        let shell = this.services.shell.clone();
                        cx.background_spawn(async move { shell.start_service() }).detach();
                    },
                ));
                let (title, body) = (t("service.missing"), t("service.missing_body"));
                return self.message("triangle-alert", title, body, Some(action), cx);
            }
            return div().flex_1().bg(cx.theme().sidebar).into_any_element();
        };
        if status.owns_background.is_none() {
            return self.message("package", t("service.outdated"), t("service.outdated_body"), None, cx);
        }
        if status.accounts == 0 {
            let action = self.current_app_button(cx);
            return self.message("user", t("prompt.no_account"), t("prompt.no_account_body"), Some(action), cx);
        }
        let main = match page {
            Page::Items => div()
                .flex_1()
                .min_w_0()
                .flex()
                .child(self.list(cx))
                .child(self.detail_pane(window, cx))
                .into_any_element(),
            Page::Watchtower => self.watchtower(cx),
            Page::Settings => self.settings_page(cx),
        };
        div().flex_1().min_h_0().flex().child(self.sidebar(cx)).child(main).into_any_element()
    }

    /// O compositor não desenha a barra de título (GNOME): ela é daqui.
    fn title_bar(&self, window: &Window, cx: &mut Context<Self>) -> Option<TitleBar> {
        matches!(window.window_decorations(), Decorations::Client { .. }).then(|| {
            TitleBar::new().child(div().px_2().text_size(px(13.)).child(t("app.name"))).on_close_window(cx.listener(
                |this, _, window, cx| {
                    if this.may_close(cx) {
                        window.remove_window();
                    }
                },
            ))
        })
    }

    fn update_note(&self, cx: &Context<Self>) -> Option<AnyElement> {
        let (toast, text) = {
            let toast = self.state.read(cx).store.toast.clone()?;
            let text = dialogs::notice_text(&toast.notice);
            (toast, text)
        };
        let failed = dialogs::is_failure(&toast.notice);
        let (name, color) = if failed { ("triangle-alert", cx.theme().danger) } else { ("check", cx.theme().success) };
        Some(
            div()
                .absolute()
                .right(px(20.))
                .bottom(px(56.))
                .max_w(px(480.))
                .child(
                    parts::card(cx)
                        .id("toast")
                        .test_support()
                        .role(Role::Status)
                        .aria_label(text.clone())
                        .flex_row()
                        .items_center()
                        .gap_3()
                        .px(px(14.))
                        .py(px(10.))
                        .shadow_lg()
                        .child(icon(name, px(16.), color))
                        .child(div().min_w_0().child(text))
                        .children(toast.undo.is_some().then(|| {
                            let undo = self.state.clone();
                            Button::new("toast-undo")
                                .outline()
                                .label(t("toast.undo"))
                                .on_click(move |_, _, cx| undo.update(cx, |state, cx| state.act(cx, Store::undo)))
                        })),
                )
                .into_any_element(),
        )
    }
}

impl Render for MainWindow {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let title = self.title_bar(window, cx);
        let content = self.content(window, cx);
        let toast = self.update_note(cx);
        let dialog = self.dialog_layer(window, cx);
        div()
            .id("main")
            .track_focus(&self.focus)
            .relative()
            .size_full()
            .flex()
            .flex_col()
            .bg(cx.theme().background)
            .font_family(cx.theme().font_family.clone())
            .text_size(cx.theme().font_size)
            .text_color(cx.theme().foreground)
            .capture_key_down(cx.listener(Self::on_key))
            .children(title)
            .child(content)
            .children(toast)
            .children(dialog)
    }
}

/// O título da janela, que o compositor mostra.
pub fn window_title() -> SharedString {
    t("app.name")
}
