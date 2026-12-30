//! Os painéis em janelas sem tela: teclado, foco, nomes e o que vai ao daemon.

use std::cell::Cell;
use std::rc::Rc;
use std::time::Duration;

use gpui_kit::test::{ElementSnapshot, TestWindowExt};
use gpui_kit::{AnyWindowHandle, App, AppContext, Entity, Role, TestAppContext, Window};
use omapasswd_next_platform::ThemePreference;
use omapasswd_proto::ipc::{RpcError, codes};
use serde_json::{Value, json};

use crate::ipc::{Event, Reply};
use crate::panel::{Look, PanelEvent};
use crate::prompt::{ARM_AFTER, PromptPanel};
use crate::quick::QuickPanel;
use crate::state::AppState;
use crate::store::{Method, Scope};
use crate::unlock::{Draft, error_text};
use crate::{i18n, theme};

const PASSWORD: &str = "cobre-Lago7";

struct Panel {
    cx: TestAppContext,
    window: AnyWindowHandle,
    state: Entity<AppState>,
    closed: Rc<Cell<bool>>,
    opened_app: Rc<Cell<bool>>,
}

fn status(locked: bool) -> Value {
    json!({ "locked": locked, "accounts": 1, "background_app": "next" })
}

fn error(code: i64, message: &str) -> Reply {
    Err(RpcError { code, message: message.into() })
}

impl Panel {
    fn open(cx: &TestAppContext, scope: Scope, look: Look, draft: Draft) -> Self {
        let mut cx = cx.clone();
        let state = cx.update(|cx| {
            gpui_kit::init(cx);
            theme::init(ThemePreference::Light, false, cx);
            cx.new(|_| AppState::new(scope.clone(), None))
        });
        let (closed, opened_app) = (Rc::new(Cell::new(false)), Rc::new(Cell::new(false)));
        let on_event = {
            let (closed, opened_app) = (closed.clone(), opened_app.clone());
            move |event: &PanelEvent| match event {
                PanelEvent::Closed => closed.set(true),
                PanelEvent::OpenCurrentApp => opened_app.set(true),
                PanelEvent::Drawn => {}
            }
        };
        let shared = state.clone();
        let window: AnyWindowHandle = if scope == Scope::Quick {
            let window = cx.add_window(move |window, cx| QuickPanel::new(shared, look, window, cx));
            let view = cx.update(|cx| window.entity(cx).unwrap());
            cx.update(|cx| cx.subscribe(&view, move |_, event, _| on_event(event)).detach());
            window.into()
        } else {
            let window = cx.add_window(move |window, cx| PromptPanel::new(shared, look, draft, window, cx));
            let view = cx.update(|cx| window.entity(cx).unwrap());
            cx.update(|cx| cx.subscribe(&view, move |_, event, _| on_event(event)).detach());
            window.into()
        };
        let mut panel = Self { cx, window, state, closed, opened_app };
        panel.event(Event::Connected);
        panel
    }

    fn prompt(cx: &TestAppContext, kind: &str, details: Value) -> Self {
        let mut panel = Self::open(cx, Scope::Prompt("p".into()), Look::Still, Draft::default());
        assert!(panel.sent("prompt.get").is_none(), "antes do primeiro quadro, o pedido não é deste app");
        panel.drawn();
        panel.reply("prompt.get", Ok(json!({ "id": "p", "kind": kind, "details": details })));
        panel.reply("status", Ok(status(kind == "unlock")));
        panel
    }

    fn quick(cx: &TestAppContext, look: Look) -> Self {
        let mut panel = Self::open(cx, Scope::Quick, look, Draft::default());
        panel.reply("status", Ok(status(false)));
        panel.reply("search", Ok(items()));
        panel
    }

    fn drawn(&mut self) {
        self.state.update(&mut self.cx, |state, cx| state.act(cx, |store| store.drawn()));
        self.frame();
    }

    fn event(&mut self, event: Event) {
        self.state.update(&mut self.cx, |state, cx| state.act(cx, |store| store.on_event(event)));
        self.frame();
    }

    fn notify(&mut self, method: &str, params: Value) {
        self.event(Event::Notification { method: method.into(), params });
    }

    /// Responde à chamada mais antiga de `method`.
    fn reply(&mut self, method: &str, reply: Reply) -> Value {
        let mut call = self
            .state
            .update(&mut self.cx, |state, _| {
                let at = state.sent.iter().position(|c| c.method == method)?;
                Some(state.sent.remove(at))
            })
            .unwrap_or_else(|| panic!("{method} não foi chamado"));
        let ticket = call.ticket();
        self.state.update(&mut self.cx, |state, cx| state.act(cx, |store| store.on_reply(ticket, reply)));
        self.frame();
        call.params.0.take()
    }

    fn sent(&mut self, method: &str) -> Option<Value> {
        self.state.read_with(&self.cx, |state, _| {
            state.sent.iter().rev().find(|c| c.method == method).map(|c| c.params.0.clone())
        })
    }

    fn update<R>(&mut self, f: impl FnOnce(&mut Window, &mut App) -> R) -> R {
        self.cx.update_window(self.window, |_, window, cx| f(window, cx)).unwrap()
    }

    fn frame(&mut self) {
        // Dois quadros: o temporizador de armar começa depois do primeiro.
        for _ in 0..2 {
            self.update(|window, cx| window.render_frame(cx));
            self.cx.run_until_parked();
        }
    }

    fn wait(&mut self, time: Duration) {
        self.cx.executor().advance_clock(time);
        self.frame();
    }

    fn press(&mut self, key: &str) {
        self.update(|window, cx| window.press(key, cx));
        self.frame();
    }

    fn input(&mut self, text: &str) {
        self.update(|window, cx| window.input(text, cx));
        self.frame();
    }

    fn click(&mut self, id: &'static str) {
        self.update(|window, cx| window.click(id, cx));
        self.frame();
    }

    fn find(&mut self, id: &'static str) -> Option<ElementSnapshot> {
        self.update(|window, _| window.try_find(id))
    }

    fn label(&mut self, id: &'static str) -> String {
        self.find(id).unwrap_or_else(|| panic!("{id} não está na tela")).label().unwrap_or_default().to_owned()
    }

    fn focused(&mut self, id: &'static str) -> bool {
        self.find(id).and_then(|e| e.focused()) == Some(true)
    }

    fn answer(&mut self) -> Option<Value> {
        self.sent("prompt.answer").map(|mut p| p["answer"].take())
    }
}

fn items() -> Value {
    let item = |id: &str, title: &str, user: &str| {
        json!({ "vault_id": "v", "vault": "Pessoal", "id": id, "title": title, "kind": "login",
                "username": user, "urls": [], "favorite": false, "has_totp": false })
    };
    json!([item("a", "Banco Exemplo", "maria.silva"), item("b", "GitHub", "maria.dev"), item("c", "Padaria", "")])
}

fn denied() -> Option<Value> {
    Some(json!({ "approved": false }))
}

// Campos do painel de desbloqueio.

#[gpui_kit::test]
fn typing_and_enter_unlock_without_the_mouse(cx: &mut TestAppContext) {
    let mut p = Panel::prompt(cx, "unlock", json!({ "requested_by": "native-host" }));
    assert_eq!(p.label("panel-title"), "The browser extension asked to unlock the vault");
    assert_eq!(p.label("unlock-deny"), "Deny");
    p.input(PASSWORD);
    p.press("enter");
    assert_eq!(p.sent("unlock"), Some(json!({ "password": PASSWORD })));
    // Destravar fecha o pedido no daemon antes da resposta; o painel espera por ela.
    p.notify("prompt_closed", json!({ "id": "p" }));
    assert!(!p.closed.get());
    p.reply("unlock", Ok(json!({ "unlocked": ["c"] })));
    assert!(p.closed.get());
    assert_eq!(p.answer(), None, "o daemon já atendeu quem esperava");
}

#[gpui_kit::test]
fn a_wrong_password_shows_the_error_and_takes_another(cx: &mut TestAppContext) {
    let mut p = Panel::prompt(cx, "unlock", json!({ "requested_by": "cli" }));
    p.input("errada");
    p.press("enter");
    p.reply("unlock", error(codes::UNLOCK_FAILED, "dados incorretos"));
    assert_eq!(p.label("unlock-error"), "Wrong master password. Try again.");
    assert!(p.focused("unlock-password"));
    p.input(PASSWORD);
    assert!(p.find("unlock-error").is_none(), "o erro sai quando se digita de novo");
    p.press("enter");
    assert_eq!(p.sent("unlock"), Some(json!({ "password": PASSWORD })), "sem o texto da tentativa anterior");
    assert!(!p.closed.get());
}

#[gpui_kit::test]
fn escape_cancels_without_unlocking(cx: &mut TestAppContext) {
    let mut p = Panel::prompt(cx, "unlock", json!({ "requested_by": "gui" }));
    assert_eq!((p.label("panel-title"), p.label("unlock-deny")), ("Vault locked".into(), "Cancel".into()));
    p.input("meia-senha");
    p.press("escape");
    assert_eq!(p.answer(), denied());
    assert!(p.closed.get() && p.sent("unlock").is_none());
}

#[gpui_kit::test]
fn the_password_never_reaches_the_screen_reader(cx: &mut TestAppContext) {
    let mut p = Panel::prompt(cx, "unlock", json!({ "requested_by": "gui" }));
    p.input(PASSWORD);
    let field = p.find("unlock-password").unwrap();
    assert_eq!(field.label(), Some("Master password"));
    assert!(!field.value().unwrap_or_default().contains(PASSWORD));
}

#[gpui_kit::test]
fn only_the_available_methods_are_offered(cx: &mut TestAppContext) {
    let mut p = Panel::prompt(cx, "unlock", json!({ "requested_by": "gui" }));
    for id in ["unlock-quick", "unlock-show-key", "unlock-key-notice"] {
        assert!(p.find(id).is_none(), "{id}");
    }
    p.notify("settings_changed", Value::Null);
    let mut all = status(true);
    all["quick_unlock"] = json!(true);
    all["fingerprint"] = json!(true);
    all["security_key"] = json!({ "enrolled": true, "library": true, "connected": true, "password_required": false });
    p.reply("status", Ok(all.clone()));
    assert_eq!(p.label("unlock-quick"), "Unlock with fingerprint");
    p.click("unlock-show-key");
    assert!(p.focused("unlock-pin"));
    p.input("1234");
    p.press("enter");
    assert_eq!(p.sent("unlock.fido2"), Some(json!({ "pin": "1234" })));
    p.reply("unlock.fido2", error(codes::SECURITY_KEY, "PIN incorreto"));
    assert!(p.label("unlock-error").contains("Check the PIN"));
    assert!(p.focused("unlock-pin"));

    p.notify("settings_changed", Value::Null);
    all["security_key"]["password_required"] = json!(true);
    // O pedido de estado da falha e o do aviso.
    p.reply("status", Ok(all.clone()));
    p.reply("status", Ok(all));
    assert!(p.find("unlock-key").is_none(), "depois de 14 dias, só a senha mestra");
    assert!(p.label("unlock-key-notice").contains("14 days"));
}

#[gpui_kit::test]
fn the_panel_stays_while_the_system_asks_for_the_fingerprint(cx: &mut TestAppContext) {
    let mut p = Panel::prompt(cx, "unlock", json!({ "requested_by": "gui" }));
    p.notify("settings_changed", Value::Null);
    let mut quick = status(true);
    quick["quick_unlock"] = json!(true);
    p.reply("status", Ok(quick));
    p.click("unlock-quick");
    p.wait(Duration::from_secs(30));
    assert!(!p.closed.get());
    p.reply("unlock.quick", error(codes::DENIED, "negada"));
    assert_eq!(p.label("unlock-error"), "The system sign-in was denied.");
}

#[gpui_kit::test]
fn without_an_account_it_offers_the_current_app(cx: &mut TestAppContext) {
    let mut p = Panel::prompt(cx, "unlock", json!({ "requested_by": "native-host" }));
    p.notify("settings_changed", Value::Null);
    p.reply("status", Ok(json!({ "locked": true, "accounts": 0 })));
    assert!(p.find("unlock-password").is_none());
    assert_eq!(p.label("panel-title"), "Sign in to an account to use omapasswd");
    p.click("prompt-open-app");
    assert!(p.opened_app.get() && p.closed.get());
    assert_eq!(p.answer(), denied());
}

#[gpui_kit::test]
fn escape_still_works_when_the_password_field_goes_away(cx: &mut TestAppContext) {
    let mut p = Panel::prompt(cx, "unlock", json!({ "requested_by": "native-host" }));
    assert!(p.focused("unlock-password"));
    p.notify("settings_changed", Value::Null);
    p.reply("status", Ok(json!({ "locked": true, "accounts": 0 })));
    p.press("escape");
    assert_eq!(p.answer(), denied());
}

#[gpui_kit::test]
fn a_new_window_keeps_what_was_typed(cx: &mut TestAppContext) {
    let draft = Draft { password: PASSWORD[..5].to_owned().into(), ..Draft::default() };
    let mut p = Panel::open(cx, Scope::Prompt("p".into()), Look::Still, draft);
    p.drawn();
    p.reply("prompt.get", Ok(json!({ "id": "p", "kind": "unlock", "details": { "requested_by": "gui" } })));
    p.input(&PASSWORD[5..]);
    p.press("enter");
    assert_eq!(p.sent("unlock"), Some(json!({ "password": PASSWORD })));
}

#[gpui_kit::test]
fn a_request_that_is_gone_never_appears(cx: &mut TestAppContext) {
    let mut p = Panel::open(cx, Scope::Prompt("p".into()), Look::Drop, Draft::default());
    p.drawn();
    p.reply("prompt.get", error(codes::NOT_FOUND, "pedido não existe mais"));
    assert!(p.closed.get());
    assert!(p.find("prompt-card").is_none());
}

#[gpui_kit::test]
fn closing_elsewhere_or_losing_the_daemon_closes_the_panel(cx: &mut TestAppContext) {
    let mut p = Panel::prompt(cx, "cli.approve", json!({ "terminal": "ghostty" }));
    p.notify("prompt_closed", json!({ "id": "outro" }));
    assert!(!p.closed.get());
    p.notify("prompt_closed", json!({ "id": "p" }));
    assert!(p.closed.get());

    let mut p = Panel::prompt(cx, "cli.approve", json!({ "terminal": "ghostty" }));
    p.event(Event::Disconnected);
    assert!(p.closed.get());
    assert_eq!(p.answer(), None);
}

#[gpui_kit::test]
fn an_unlock_in_progress_ends_before_the_panel_closes(cx: &mut TestAppContext) {
    let mut p = Panel::prompt(cx, "unlock", json!({ "requested_by": "gui" }));
    p.input(PASSWORD);
    p.press("enter");
    p.notify("prompt_closed", json!({ "id": "p" }));
    assert!(!p.closed.get());
    p.reply("unlock", error(codes::UNLOCK_FAILED, "x"));
    assert!(p.closed.get());
}

#[gpui_kit::test]
fn the_panel_slides_back_before_closing(cx: &mut TestAppContext) {
    let mut p = Panel::open(cx, Scope::Prompt("p".into()), Look::Drop, Draft::default());
    p.drawn();
    p.reply("prompt.get", Ok(json!({ "id": "p", "kind": "cli.approve", "details": { "terminal": "ghostty" } })));
    p.press("escape");
    assert_eq!(p.answer(), denied(), "a resposta não espera a animação");
    assert!(!p.closed.get());
    p.wait(crate::panel::SLIDE);
    assert!(p.closed.get());
}

// Aprovar exige um gesto deliberado.

fn ssh() -> Value {
    json!({ "key": "Servidor", "host": "homelab.exemplo.com", "process": "ssh", "pid": 48213, "can_remember": true })
}

#[gpui_kit::test]
fn stray_keys_never_approve(cx: &mut TestAppContext) {
    let mut p = Panel::prompt(cx, "cli.approve", json!({ "terminal": "ghostty" }));
    assert_eq!(p.label("panel-title"), "Allow the terminal “ghostty” to access omapasswd?");
    for id in ["prompt-deny", "prompt-allow"] {
        assert!(!p.focused(id), "nenhum botão nasce escolhido");
    }
    for key in ["space", "enter", "a"] {
        p.press(key);
    }
    p.wait(ARM_AFTER * 2);
    p.press("space");
    p.press("enter");
    assert_eq!(p.answer(), None);
}

#[gpui_kit::test]
fn a_double_click_does_not_reach_the_next_request(cx: &mut TestAppContext) {
    let mut p = Panel::prompt(cx, "ssh.sign", ssh());
    assert_eq!(p.find("prompt-allow").unwrap().disabled(), Some(true));
    p.click("prompt-allow");
    p.click("prompt-remember");
    assert_eq!(p.answer(), None);
    p.wait(ARM_AFTER - Duration::from_millis(50));
    p.click("prompt-allow");
    assert_eq!(p.answer(), None);
    p.wait(Duration::from_millis(60));
    p.click("prompt-allow");
    assert_eq!(p.answer(), Some(json!({ "approved": true })));
    assert!(p.closed.get());
}

#[gpui_kit::test]
fn the_keyboard_alone_is_enough(cx: &mut TestAppContext) {
    let mut p = Panel::prompt(cx, "ssh.sign", ssh());
    assert_eq!(p.label("panel-body"), "For homelab.exemplo.com, requested by ssh (PID 48213).");
    p.wait(ARM_AFTER);
    p.press("tab");
    assert!(p.focused("prompt-deny"));
    p.press("tab");
    assert!(p.focused("prompt-remember"));
    p.press("enter");
    assert_eq!(p.answer(), Some(json!({ "approved": true, "remember": true })));

    let mut p = Panel::prompt(cx, "ssh.sign", ssh());
    p.wait(ARM_AFTER);
    p.press("shift-tab");
    assert!(p.focused("prompt-allow"));
    p.press("space");
    assert_eq!(p.answer(), Some(json!({ "approved": true })));
}

#[gpui_kit::test]
fn denying_works_from_the_start_and_only_once(cx: &mut TestAppContext) {
    let mut p = Panel::prompt(cx, "ssh.sign", ssh());
    p.click("prompt-deny");
    assert_eq!(p.answer(), denied());
    p.press("escape");
    let answers = p.state.read_with(&p.cx, |s, _| s.sent.iter().filter(|c| c.method == "prompt.answer").count());
    assert_eq!(answers, 1);
}

#[gpui_kit::test]
fn ssh_requests_say_where_the_signature_goes(cx: &mut TestAppContext) {
    let mut forwarded = ssh();
    forwarded["forwarded"] = json!(true);
    forwarded["can_remember"] = json!(false);
    forwarded["via"] = json!("bastion");
    let mut p = Panel::prompt(cx, "ssh.sign", forwarded);
    assert!(p.label("panel-body").starts_with("Forwarded from bastion to homelab.exemplo.com"));
    assert!(p.find("prompt-remember").is_none());

    let mut p = Panel::prompt(cx, "ssh.sign", json!({ "key": "k", "namespace": "git", "process": "git" }));
    assert_eq!(p.label("panel-body"), "For a Git commit, requested by git.");
}

// Acesso rápido.

#[gpui_kit::test]
fn searching_and_copying_the_first_result(cx: &mut TestAppContext) {
    let mut p = Panel::quick(cx, Look::Still);
    assert!(p.focused("quick-query"));
    p.input("ban");
    p.input("co");
    assert_eq!(p.sent("search"), Some(json!({ "query": "banco" })));
    // As respostas das buscas intermediárias não valem mais.
    p.reply("search", Ok(json!([])));
    assert_eq!(p.state.read_with(&p.cx, |s, _| s.store.items.len()), 3);
    p.press("ctrl-c");
    assert_eq!(p.sent("copy"), Some(json!({ "vault_id": "v", "item_id": "a", "field": "password" })));
    assert!(!p.closed.get());
    p.reply("copy", Ok(json!({ "copied": "password" })));
    assert!(p.closed.get());
}

#[gpui_kit::test]
fn arrows_choose_and_each_shortcut_copies_its_field(cx: &mut TestAppContext) {
    let mut p = Panel::quick(cx, Look::Still);
    p.press("up");
    for _ in 0..2 {
        p.press("down");
    }
    p.press("up");
    for (key, field) in [("ctrl-shift-c", "username"), ("ctrl-alt-c", "totp"), ("enter", "password")] {
        p.press(key);
        assert_eq!(p.sent("copy"), Some(json!({ "vault_id": "v", "item_id": "b", "field": field })), "{key}");
    }
    p.press("down");
    p.press("down");
    p.press("down");
    p.click("quick-username");
    assert_eq!(p.sent("copy").unwrap()["item_id"], json!("c"), "a lista não dá a volta");
}

#[gpui_kit::test]
fn a_missing_field_is_explained_and_the_panel_stays(cx: &mut TestAppContext) {
    let mut p = Panel::quick(cx, Look::Still);
    p.press("ctrl-alt-c");
    p.reply("copy", error(codes::NOT_FOUND, "o item não tem o campo totp"));
    assert_eq!(p.label("quick-notice"), "Banco Exemplo has no 2FA code.");
    assert!(!p.closed.get());
    p.press("down");
    assert!(p.find("quick-notice").is_none());
}

#[gpui_kit::test]
fn selected_text_is_copied_instead_of_the_password(cx: &mut TestAppContext) {
    let mut p = Panel::quick(cx, Look::Still);
    p.input("ban");
    p.press("ctrl-a");
    p.press("ctrl-c");
    assert_eq!(p.sent("copy"), None);
    assert_eq!(p.cx.read_from_clipboard().and_then(|c| c.text()).as_deref(), Some("ban"));
}

#[gpui_kit::test]
fn a_locked_vault_asks_to_unlock_first(cx: &mut TestAppContext) {
    let mut p = Panel::open(cx, Scope::Quick, Look::Still, Draft::default());
    p.reply("status", Ok(status(true)));
    assert!(p.find("quick-query").is_none());
    p.input(PASSWORD);
    p.press("enter");
    p.reply("unlock", Ok(json!({ "unlocked": ["c"] })));
    p.reply("status", Ok(status(false)));
    p.reply("search", Ok(items()));
    assert!(p.focused("quick-query"), "a busca recebe o teclado");

    // Travar com o painel aberto tira os itens da tela.
    p.notify("locked", Value::Null);
    assert!(p.find("unlock-password").is_some());
    assert_eq!(p.state.read_with(&p.cx, |s, _| s.store.items.len()), 0);
}

#[gpui_kit::test]
fn quick_access_closes_like_a_menu(cx: &mut TestAppContext) {
    let mut p = Panel::quick(cx, Look::Still);
    p.press("escape");
    assert!(p.closed.get());

    for (look, closes) in [(Look::Still, true), (Look::Modal, false)] {
        let mut p = Panel::quick(cx, look);
        p.update(|window, _| window.activate_window());
        p.frame();
        assert!(!p.closed.get());
        // Outra janela toma o foco.
        let other = p.cx.add_window(|_, _| gpui_kit::Empty);
        other.update(&mut p.cx, |_, window, _| window.activate_window()).unwrap();
        p.cx.run_until_parked();
        assert_eq!(p.closed.get(), closes, "{look:?}");
    }
}

#[gpui_kit::test]
fn the_list_has_names_and_roles(cx: &mut TestAppContext) {
    let mut p = Panel::quick(cx, Look::Still);
    let (role, label, size) = p.update(|window, _| {
        let close = window.find("quick-close");
        (close.role(), close.label().map(str::to_owned), close.bounds().size)
    });
    let row = p.update(|window, _| window.find(("quick-item", 0usize)));
    assert_eq!(
        (row.role(), row.label(), row.selected()),
        (Some(Role::ListBoxOption), Some("Banco Exemplo"), Some(true))
    );
    assert_eq!((role, label.as_deref()), (Some(Role::Button), Some("Close")));
    assert!(size.height >= gpui_kit::px(24.));
}

#[gpui_kit::test]
fn a_missing_service_is_explained(cx: &mut TestAppContext) {
    let mut p = Panel::quick(cx, Look::Still);
    p.event(Event::Disconnected);
    assert_eq!(p.label("panel-title"), "The local service is not responding");
    p.event(Event::Connected);
    p.reply("status", Ok(status(false)));
    p.reply("search", Ok(items()));
    assert!(p.find("quick-query").is_some());
}

#[test]
fn failures_are_in_the_language_of_the_app() {
    let text = |method, code, message: &str| error_text(method, &RpcError { code, message: message.into() });
    assert_eq!(
        text(Method::Password, codes::UNLOCK_FAILED, "muitas tentativas; aguarde 4 s"),
        "Too many attempts. Wait 4 seconds."
    );
    assert!(text(Method::Quick, codes::UNLOCK_FAILED, "expirou").contains("expired"));
    assert!(text(Method::Key, codes::PASSWORD_REQUIRED, "x").contains("14 days"));
    assert!(!i18n::portuguese());
}
