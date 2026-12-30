//! O que aparece por cima da janela: o menu de item novo, os atalhos, a
//! confirmação de descarte, o gerador e as funções que ficam no app atual.

use gpui_kit::base::FocusTrapElement;
use gpui_kit::component::ActiveTheme;
use gpui_kit::component::button::{Button, ButtonVariants};
use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, Context, Entity, KeyDownEvent, MouseButton, Role, SharedString, Subscription, Window, div, px,
};
use omapasswd_proto::ipc::codes;

use super::MainWindow;
use super::editor::EditorEvent;
use super::generator::{Generator, GeneratorEvent};
use super::parts::{heading, icon, label};
use crate::fields;
use crate::i18n::{t, tf};
use crate::icons;
use crate::panel::{after_frame, notice};
use crate::quick::key;
use crate::store::{Intent, Notice, Store};
use crate::theme::PANEL_RADIUS;

pub enum Dialog {
    New,
    Shortcuts,
    Discard,
    /// A função que fica no app atual e, se ele não abriu, o motivo.
    CurrentApp(SharedString, Option<SharedString>),
    Generator(Entity<Generator>, #[allow(dead_code, reason = "vive com o diálogo")] Subscription),
}

const SHORTCUTS: [(&str, &str); 9] = [
    ("Ctrl F", "shortcuts.search"),
    ("Ctrl N", "shortcuts.new"),
    ("↑ ↓  Enter", "shortcuts.list"),
    ("Ctrl C", "shortcuts.password"),
    ("Ctrl ⇧ C", "shortcuts.username"),
    ("Ctrl Alt C", "shortcuts.totp"),
    ("Ctrl S", "shortcuts.save"),
    ("Ctrl L", "shortcuts.lock"),
    ("?", "shortcuts.help"),
];

pub fn notice_text(text: &Notice) -> SharedString {
    match text {
        Notice::Copied(label, seconds) => tf("toast.copied", &[("field", label), ("seconds", &seconds.to_string())]),
        Notice::NothingToCopy(title, label) => tf("toast.nothing", &[("item", title), ("field", label)]),
        Notice::CopyFailed => t("quick.copy_failed"),
        Notice::Trashed(title) => tf("toast.trashed", &[("item", title)]),
        Notice::Ignored => t("toast.ignored"),
        Notice::Checked => t("toast.checked"),
        Notice::CheckIncomplete => t("toast.check_incomplete"),
        Notice::NoVault => t("toast.no_vault"),
        Notice::Failed(e) if e.code == codes::DENIED => t("edit.read_only"),
        Notice::Failed(e) => tf("toast.failed", &[("reason", &e.message)]),
    }
}

pub fn is_failure(notice: &Notice) -> bool {
    matches!(
        notice,
        Notice::NothingToCopy(..) | Notice::CopyFailed | Notice::CheckIncomplete | Notice::NoVault | Notice::Failed(_)
    )
}

impl MainWindow {
    pub(super) fn open_dialog(&mut self, dialog: Dialog, window: &mut Window, cx: &mut Context<Self>) {
        if self.dialog.is_none() {
            self.before_dialog = window.focused(cx);
        }
        self.dialog = Some(dialog);
        self.dialog_focus.focus(window, cx);
        self.focus_first(5, window, cx);
        cx.notify();
    }

    /// O primeiro controle do diálogo, que só existe depois de desenhado. Um quadro
    /// já marcado antes de abrir passa sem ele, por isso as tentativas.
    fn focus_first(&self, tries: u8, window: &mut Window, cx: &mut Context<Self>) {
        after_frame(window, cx, move |this, window, cx| {
            if this.dialog.is_none() || !this.dialog_focus.is_focused(window) {
                return;
            }
            this.step_in_dialog(true, window, cx);
            if tries > 1 && this.dialog_focus.is_focused(window) {
                this.focus_first(tries - 1, window, cx);
                cx.notify();
            }
        });
    }

    /// O controle seguinte (ou o anterior) do diálogo, dando a volta.
    fn step_in_dialog(&self, forward: bool, window: &mut Window, cx: &mut Context<Self>) {
        let mut seen = Vec::new();
        loop {
            if forward {
                window.focus_next(cx);
            } else {
                window.focus_prev(cx);
            }
            if self.dialog_focus.contains_focused(window, cx) {
                return;
            }
            let focused = window.focused(cx);
            if seen.contains(&focused) {
                // Nada nele recebe o teclado ainda.
                return self.dialog_focus.focus(window, cx);
            }
            seen.push(focused);
        }
    }

    pub(super) fn close_dialog(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(Dialog::Generator(..)) = self.dialog.take() {
            self.act(cx, |store| {
                store.generated = None;
                Vec::new()
            });
        }
        if let Some(focus) = self.before_dialog.take() {
            focus.focus(window, cx);
        }
        cx.notify();
    }

    /// Sai do diálogo sem escolher nada.
    pub(super) fn dismiss(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(Dialog::Discard) = self.dialog {
            self.act(cx, |store| {
                store.keep_editing();
                Vec::new()
            });
        }
        self.close_dialog(window, cx);
    }

    pub(super) fn open_current_app(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let shell = self.services.shell.clone();
        cx.spawn_in(window, async move |this, cx| {
            let opened = cx.background_spawn(async move { shell.open_current_app() }).await;
            let _ = this.update_in(cx, |this, window, cx| match (opened, &this.dialog) {
                (Ok(()), Some(Dialog::CurrentApp(..))) => this.close_dialog(window, cx),
                (Ok(()), _) => {}
                (Err(reason), dialog) => {
                    let function = match dialog {
                        Some(Dialog::CurrentApp(function, _)) => function.clone(),
                        _ => t("prompt.no_account"),
                    };
                    let reason = tf("current.failed", &[("reason", &reason)]);
                    this.open_dialog(Dialog::CurrentApp(function, Some(reason)), window, cx);
                }
            });
        })
        .detach();
    }

    pub(super) fn on_editor(&mut self, event: &EditorEvent, window: &mut Window, cx: &mut Context<Self>) {
        let EditorEvent::Generate = event;
        let state = self.state.clone();
        let generator = cx.new(|cx| Generator::new(state, cx));
        let subscription = cx.subscribe_in(&generator, window, |this, _, event, window, cx| {
            let generated = this.state.read(cx).store.generated.as_ref();
            let password = generated.and_then(|g| g.0.as_str()).map(str::to_owned);
            this.close_dialog(window, cx);
            if let (GeneratorEvent::Use, Some(password), Some((_, editor))) = (event, password, &this.editor) {
                editor.clone().update(cx, |editor, cx| editor.use_password(password, window, cx));
            }
        });
        self.open_dialog(Dialog::Generator(generator, subscription), window, cx);
    }

    pub(super) fn dialog_layer(&self, _: &mut Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        let dialog = self.dialog.as_ref()?;
        let (width, name, body) = match dialog {
            Dialog::New => return Some(self.new_menu(cx)),
            Dialog::Shortcuts => (420., t("shortcuts.title"), self.shortcuts(cx)),
            Dialog::Discard => (420., t("discard.title"), self.discard(cx)),
            Dialog::CurrentApp(function, error) => {
                (440., function.clone(), self.elsewhere(function, error.clone(), cx))
            }
            Dialog::Generator(generator, _) => (440., t("generator.title"), generator.clone().into_any_element()),
        };
        let card = div()
            .w(px(width))
            .p_6()
            .rounded(PANEL_RADIUS)
            .border_1()
            .border_color(cx.theme().border)
            .bg(cx.theme().background)
            .shadow_xl()
            .occlude()
            .child(body)
            .id("dialog-card")
            .role(Role::Dialog)
            .aria_label(name)
            .track_focus(&self.dialog_focus)
            .focus_trap("dialog", &self.dialog_focus);
        Some(
            div()
                .absolute()
                .inset_0()
                .occlude()
                .flex()
                .items_center()
                .justify_center()
                .bg(cx.theme().overlay)
                .child(card)
                .into_any_element(),
        )
    }

    fn on_menu_key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        match event.keystroke.key.as_str() {
            "down" => self.step_in_dialog(true, window, cx),
            "up" => self.step_in_dialog(false, window, cx),
            _ => return,
        }
        cx.stop_propagation();
    }

    fn new_menu(&self, cx: &mut Context<Self>) -> AnyElement {
        let items = fields::KINDS.iter().map(|(kind, name)| {
            let look = icons::for_item(kind, "", "").name;
            Button::new(*kind)
                .ghost()
                .w_full()
                .role(Role::MenuItem)
                .accessibility_label(t(name))
                .child(
                    div()
                        .w_full()
                        .flex()
                        .items_center()
                        .gap_2()
                        .child(icon(look, px(16.), cx.theme().foreground))
                        .child(t(name)),
                )
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.close_dialog(window, cx);
                    if fields::editable(kind) {
                        this.act(cx, |store| store.request(Intent::New(kind)));
                    } else {
                        this.open_dialog(Dialog::CurrentApp(t("new.ssh"), None), window, cx);
                    }
                }))
        });
        let menu = div()
            .w(px(210.))
            .p_1()
            .flex()
            .flex_col()
            .rounded(cx.theme().radius_lg)
            .border_1()
            .border_color(cx.theme().border)
            .bg(cx.theme().background)
            .shadow_lg()
            .occlude()
            .children(items)
            .id("new-menu")
            .role(Role::Menu)
            .aria_label(t("new.title"))
            .on_key_down(cx.listener(Self::on_menu_key))
            .track_focus(&self.dialog_focus)
            .focus_trap("dialog", &self.dialog_focus);
        div()
            .absolute()
            .inset_0()
            .occlude()
            .on_mouse_down(MouseButton::Left, cx.listener(|this, _, window, cx| this.dismiss(window, cx)))
            .child(div().absolute().top(px(46.)).left(px(60.)).child(menu))
            .into_any_element()
    }

    fn shortcuts(&self, cx: &mut Context<Self>) -> AnyElement {
        div()
            .flex()
            .flex_col()
            .gap_3()
            .child(heading("dialog-title", t("shortcuts.title"), px(18.)))
            .children(SHORTCUTS.iter().enumerate().map(|(at, (keys, text))| {
                div()
                    .id(("shortcut", at))
                    .role(Role::Label)
                    .aria_label(format!("{keys}: {}", t(text)))
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(t(text))
                    .child(key(keys, cx))
            }))
            .child(
                div().flex().justify_end().child(
                    Button::new("dialog-close")
                        .outline()
                        .label(t("quick.close"))
                        .on_click(cx.listener(|this, _, window, cx| this.dismiss(window, cx))),
                ),
            )
            .into_any_element()
    }

    fn discard(&self, cx: &mut Context<Self>) -> AnyElement {
        div()
            .flex()
            .flex_col()
            .gap_3()
            .child(heading("dialog-title", t("discard.title"), px(18.)))
            .child(label("dialog-body", t("discard.body")).text_color(cx.theme().muted_foreground))
            .child(
                div()
                    .flex()
                    .justify_end()
                    .gap_2()
                    .pt_2()
                    .child(
                        Button::new("keep-editing")
                            .outline()
                            .label(t("discard.keep"))
                            .on_click(cx.listener(|this, _, window, cx| this.dismiss(window, cx))),
                    )
                    .child(
                        Button::new("discard")
                            .danger()
                            .label(t("discard.discard"))
                            .on_click(cx.listener(|this, _, _, cx| this.act(cx, Store::confirm_discard))),
                    ),
            )
            .into_any_element()
    }

    fn elsewhere(&self, function: &SharedString, error: Option<SharedString>, cx: &mut Context<Self>) -> AnyElement {
        div()
            .flex()
            .flex_col()
            .gap_3()
            .child(heading("dialog-title", function.clone(), px(18.)))
            .child(label("dialog-body", t("current.body")).text_color(cx.theme().muted_foreground))
            .children(error.map(|text| notice("current-error", text, cx.theme().danger)))
            .child(
                div()
                    .flex()
                    .justify_end()
                    .gap_2()
                    .pt_2()
                    .child(
                        Button::new("dialog-close")
                            .ghost()
                            .label(t("prompt.cancel"))
                            .on_click(cx.listener(|this, _, window, cx| this.dismiss(window, cx))),
                    )
                    .child(self.current_app_button(cx)),
            )
            .into_any_element()
    }
}
