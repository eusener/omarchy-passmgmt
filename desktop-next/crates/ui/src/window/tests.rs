//! A janela inteira, sem tela, contra um serviço de mentira com itens de verdade.

use std::cell::Cell;
use std::io;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use gpui_kit::component::ActiveTheme;
use gpui_kit::test::{ElementSnapshot, TestQueryExt, TestWindowExt};
use gpui_kit::{AnyWindowHandle, App, AppContext, Entity, Role, ScrollDelta, TestAppContext, Window, point, px};
use omapasswd_next_platform::{Autostart, Callback, Prefs, Shell, Surface, ThemePreference, Watch};
use omapasswd_proto::ipc::{RpcError, codes};
use serde_json::{Value, json};

use super::{MainWindow, Services};
use crate::ipc::{Event, Reply};
use crate::state::AppState;
use crate::store::{Group, Page, Scope, Store, SyncState};
use crate::{fields, i18n, theme};

const PASSWORD: &str = "cobre-Lago7-trilha-Verde";

#[derive(Default)]
struct FakeSystem {
    current_app_missing: AtomicBool,
    opened: AtomicBool,
    service_started: AtomicBool,
    autostart: AtomicBool,
    theme: Mutex<ThemePreference>,
}

impl Shell for FakeSystem {
    fn surface(&self) -> Surface {
        Surface::Panel
    }
    fn animations(&self) -> bool {
        false
    }
    fn start_service(&self) {
        self.service_started.store(true, Ordering::SeqCst);
    }
    fn open_current_app(&self) -> Result<(), String> {
        if self.current_app_missing.load(Ordering::SeqCst) {
            return Err("omapasswd-gui: não encontrado".into());
        }
        self.opened.store(true, Ordering::SeqCst);
        Ok(())
    }
    fn start_background_app(&self) -> Result<(), String> {
        Ok(())
    }
    fn open_quick(&self) -> Result<(), String> {
        Ok(())
    }
}

impl Prefs for FakeSystem {
    fn theme(&self) -> ThemePreference {
        *self.theme.lock().unwrap()
    }
    fn set_theme(&self, theme: ThemePreference) -> io::Result<()> {
        *self.theme.lock().unwrap() = theme;
        Ok(())
    }
    fn watch(&self, _: Callback) -> Option<Watch> {
        None
    }
}

impl Autostart for FakeSystem {
    fn enabled(&self) -> bool {
        self.autostart.load(Ordering::SeqCst)
    }
    fn set_enabled(&self, on: bool) -> io::Result<()> {
        self.autostart.store(on, Ordering::SeqCst);
        Ok(())
    }
}

/// O bastante do serviço: cofres, itens, lixeira, Watchtower e configurações.
struct FakeVault {
    status: Value,
    vaults: Value,
    /// (cofre, item inteiro)
    items: Vec<(String, Value)>,
    trash: Vec<(String, Value)>,
    watchtower: Value,
    settings: Value,
    refuse_saves: Option<RpcError>,
    log: Vec<(String, Value)>,
}

fn login(id: &str, title: &str, user: &str, site: &str) -> Value {
    json!({
        "schema": 1, "id": id, "title": title, "tags": [], "favorite": false, "notes": "", "fields": [],
        "attachments": [], "created_at": 1, "updated_at": 1, "use_count": 0, "last_used_at": null,
        "conflict_resolved": false,
        "data": { "type": "login", "username": user, "password": PASSWORD,
                  "urls": [{ "url": site, "exact_host": false, "allow_http": false }],
                  "totp": null, "recovery_codes": [] },
    })
}

/// Um item com tudo o que a edição não mostra.
fn full() -> Value {
    let mut item = login("gh", "GitHub", "maria.dev", "github.com");
    item["tags"] = json!(["trabalho", "código"]);
    item["notes"] = json!("Conta principal.\nSegunda linha.");
    item["fields"] = json!([
        { "id": "f1", "label": "Token", "kind": "hidden", "value": "ghp-segredo" },
        { "id": "f2", "label": "Plano", "kind": "text", "value": "Pro" },
    ]);
    item["attachments"] = json!([{ "id": "a1", "name": "x.pdf" }, { "id": "a2", "name": "y.pdf" }]);
    item["campo_do_futuro"] = json!({ "n": 1 });
    item["data"]["totp"] = json!("JBSWY3DPEHPK3PXP");
    item["data"]["urls"] = json!([
        { "url": "github.com", "exact_host": true, "allow_http": false },
        { "url": "gist.github.com", "exact_host": false, "allow_http": true },
    ]);
    item["data"]["recovery_codes"] = json!([{ "code": "aaaa", "used": true }, { "code": "bbbb", "used": false }]);
    item
}

fn other(id: &str, title: &str, data: Value) -> Value {
    let mut item = login(id, title, "", "");
    item["data"] = data;
    item
}

fn error(code: i64, message: &str) -> RpcError {
    RpcError { code, message: message.into() }
}

fn settings() -> Value {
    json!({ "auto_lock_minutes": 10, "clipboard_clear_secs": 30, "quick_unlock": false, "breach_check": true,
            "backups": true, "backup_dir": "", "lan_compare": true, "tray": true, "background_app": "current" })
}

impl FakeVault {
    fn new() -> Self {
        let card = json!({ "type": "card", "holder": "MARIA", "number": "4111111111114242", "expiry": "01/2030",
                           "cvv": "123", "pin": "", "brand": "" });
        let wifi =
            json!({ "type": "wifi_network", "ssid": "casa", "security": "sae", "password": PASSWORD, "hidden": true });
        let ssh = json!({ "type": "ssh_key", "private_key": "PRIVADA", "public_key": "ssh-ed25519 AAA", "fingerprint": "SHA256:x" });
        let items = [
            ("p", full()),
            ("p", login("banco", "Banco Exemplo", "maria.silva", "banco.example")),
            ("p", other("cartao", "Cartão do banco", card)),
            ("f", login("jogos", "Jogos", "familia", "jogos.example")),
            ("f", other("casa", "Wi-Fi de casa", wifi)),
            ("r", other("srv", "Servidor", ssh)),
            ("r", login("ro", "Só leitura", "ana", "exemplo.com")),
        ];
        Self {
            status: json!({ "locked": false, "accounts": 1, "background_app": "current", "last_sync_at": 4102444800000i64 }),
            vaults: json!([
                { "vault_id": "f", "name": "Família", "permission": "write", "shared": true },
                { "vault_id": "p", "name": "Pessoal", "permission": "admin", "shared": false },
                { "vault_id": "r", "name": "Trabalho", "permission": "read", "shared": true },
            ]),
            items: items.into_iter().map(|(v, i)| (v.to_owned(), i)).collect(),
            trash: Vec::new(),
            watchtower: json!({ "breach_check": true, "breached": [], "reused": [], "weak": [], "no_2fa": [] }),
            settings: settings(),
            refuse_saves: None,
            log: Vec::new(),
        }
    }

    fn vault_name(&self, id: &str) -> Value {
        self.vaults
            .as_array()
            .unwrap()
            .iter()
            .find(|v| v["vault_id"] == id)
            .map(|v| v["name"].clone())
            .unwrap_or_default()
    }

    fn summary(&self, vault: &str, item: &Value) -> Value {
        let urls: Vec<_> = item["data"]["urls"].as_array().into_iter().flatten().map(|u| u["url"].clone()).collect();
        json!({ "vault_id": vault, "vault": self.vault_name(vault), "id": item["id"], "title": item["title"],
                "kind": item["data"]["type"], "username": item["data"]["username"], "urls": urls,
                "favorite": item["favorite"], "has_totp": !item["data"]["totp"].is_null() })
    }

    fn find(&mut self, p: &Value) -> Result<&mut (String, Value), RpcError> {
        self.items
            .iter_mut()
            .find(|(v, i)| p["vault"] == **v && i["id"] == p["item"])
            .ok_or_else(|| error(codes::NOT_FOUND, "item não encontrado"))
    }

    fn call(&mut self, method: &str, p: Value) -> Reply {
        self.log.push((method.to_owned(), p.clone()));
        let list = |this: &Self, keep: &dyn Fn(&Value) -> bool| {
            Value::Array(this.items.iter().filter(|(_, i)| keep(i)).map(|(v, i)| this.summary(v, i)).collect())
        };
        Ok(match method {
            "status" => self.status.clone(),
            "accounts" => json!([{ "email": "maria@exemplo.com", "server_url": "https://cofre.example/" }]),
            "vaults" => self.vaults.clone(),
            "list" => list(self, &|_| true),
            "search" => {
                let query = p["query"].as_str().unwrap().to_lowercase();
                list(self, &|i| i["title"].as_str().unwrap().to_lowercase().contains(&query))
            }
            "get" => {
                let (vault, item) = self.find(&p)?.clone();
                let length = item["data"]["password"].as_str().map(str::len);
                let mut shown = item;
                if p["reveal"] != true {
                    for path in ["/data/password", "/data/totp", "/data/number", "/data/cvv", "/data/private_key"] {
                        if let Some(v) = shown.pointer_mut(path).filter(|v| !v.is_null()) {
                            *v = json!("••••••");
                        }
                    }
                    for f in shown["fields"].as_array_mut().into_iter().flatten().filter(|f| f["kind"] == "hidden") {
                        f["value"] = json!("••••••");
                    }
                }
                json!({ "vault_id": vault, "item": shown, "strength": length.map(|_| 4), "password_length": length })
            }
            "item.save" => {
                if let Some(e) = &self.refuse_saves {
                    return Err(e.clone());
                }
                let vault = p["vault"].as_str().unwrap().to_owned();
                let mut item = p["item"].clone();
                if item["id"].as_str().unwrap_or_default().is_empty() {
                    item["id"] = json!(format!("novo{}", self.items.len()));
                }
                // O que o daemon exige do item inteiro.
                for field in ["schema", "created_at", "updated_at"] {
                    assert!(item[field].is_i64(), "falta {field}");
                }
                let id = item["id"].clone();
                match self.items.iter_mut().find(|(v, i)| *v == vault && i["id"] == id) {
                    Some((_, old)) => *old = item,
                    None => self.items.push((vault.clone(), item)),
                }
                json!({ "vault_id": vault, "id": id })
            }
            "delete" => {
                self.find(&p)?;
                let at = self.items.iter().position(|(v, i)| p["vault"] == **v && i["id"] == p["item"]).unwrap();
                let gone = self.items.remove(at);
                self.trash.push(gone);
                json!({ "trashed": true })
            }
            "trash.restore" => {
                let at = self.trash.iter().position(|(_, i)| i["id"] == p["item"]).unwrap();
                let back = self.trash.remove(at);
                self.items.push(back);
                json!({ "restored": p["item"] })
            }
            "totp" => json!({ "code": "057547", "remaining": 27, "period": 30 }),
            "copy" if p["field"] == "totp" && p["item_id"] != "gh" => return Err(error(codes::NOT_FOUND, "sem")),
            "copy" => json!({ "copied": p["field"], "clear_after_secs": 30 }),
            "watchtower" | "watchtower.check" => self.watchtower.clone(),
            "watchtower.ignore" => json!({ "ignored": p["ignored"] }),
            "settings" => self.settings.clone(),
            "settings.set" => {
                self.settings = p;
                self.settings.clone()
            }
            "generate" if p["kind"] == "passphrase" => {
                json!(vec!["lago"; p["words"].as_u64().unwrap() as usize].join("-"))
            }
            "generate" => {
                let filler = if p["symbols"] == true { "#" } else { "a" };
                json!(filler.repeat(p["length"].as_u64().unwrap() as usize))
            }
            "sync" => json!([]),
            "lock" => json!({ "locked": true }),
            "unlock" => return Err(error(codes::UNLOCK_FAILED, "senha errada")),
            other => return Err(error(codes::METHOD_NOT_FOUND, other)),
        })
    }
}

struct Screen {
    cx: TestAppContext,
    window: AnyWindowHandle,
    view: Entity<MainWindow>,
    state: Entity<AppState>,
    system: Arc<FakeSystem>,
    vault: FakeVault,
}

impl Screen {
    fn with(cx: &TestAppContext, vault: FakeVault) -> Self {
        let mut cx = cx.clone();
        i18n::set_language("pt-BR");
        let system = Arc::new(FakeSystem::default());
        let state = cx.update(|cx| {
            gpui_kit::init(cx);
            theme::init(ThemePreference::Light, false, cx);
            cx.new(|_| AppState::new(Scope::Window, None))
        });
        let (window, view) = Self::open(&mut cx, &state, &system);
        let mut screen = Self { cx, window, view, state, system, vault };
        screen.event(Event::Connected);
        screen
    }

    fn open(
        cx: &mut TestAppContext,
        state: &Entity<AppState>,
        system: &Arc<FakeSystem>,
    ) -> (AnyWindowHandle, Entity<MainWindow>) {
        let services = Services {
            shell: system.clone(),
            prefs: system.clone(),
            autostart: system.clone(),
            in_tray: Rc::new(|| false),
        };
        let made = Rc::new(Cell::new(None));
        let (state, out) = (state.clone(), made.clone());
        let window = cx.add_window(move |window, cx| {
            let view = cx.new(|cx| MainWindow::new(state, services, window, cx));
            out.set(Some(view.clone()));
            gpui_kit::base::Root::new(view, window, cx)
        });
        (window.into(), made.take().unwrap())
    }

    fn new(cx: &TestAppContext) -> Self {
        Self::with(cx, FakeVault::new())
    }

    /// Com o item aberto no detalhe.
    fn viewing(cx: &TestAppContext, title: &str) -> Self {
        let mut screen = Self::new(cx);
        screen.open_item(title);
        screen
    }

    fn open_item(&mut self, title: &str) {
        let at = self.read(|s| s.listed.iter().position(|i| i.title == title)).expect("item na lista");
        self.click(("item", at));
    }

    fn event(&mut self, event: Event) {
        self.state.update(&mut self.cx, |state, cx| state.act(cx, |store| store.on_event(event)));
        self.settle();
    }

    fn notify(&mut self, method: &str) {
        self.event(Event::Notification { method: method.into(), params: Value::Null });
    }

    /// O serviço responde a tudo o que foi pedido, e a tela se desenha.
    fn settle(&mut self) {
        loop {
            self.frame();
            let calls = self.state.update(&mut self.cx, |state, _| std::mem::take(&mut state.sent));
            if calls.is_empty() {
                return;
            }
            for mut call in calls {
                let ticket = call.ticket();
                let reply = self.vault.call(call.method, call.params.0.take());
                self.state.update(&mut self.cx, |state, cx| state.act(cx, |store| store.on_reply(ticket, reply)));
            }
        }
    }

    fn frame(&mut self) {
        for _ in 0..2 {
            self.update(|window, cx| window.render_frame(cx));
            self.cx.run_until_parked();
        }
    }

    fn update<R>(&mut self, f: impl FnOnce(&mut Window, &mut App) -> R) -> R {
        self.cx.update_window(self.window, |_, window, cx| f(window, cx)).unwrap()
    }

    fn read<R>(&self, f: impl FnOnce(&Store) -> R) -> R {
        self.state.read_with(&self.cx, |state, _| f(&state.store))
    }

    fn wait(&mut self, time: Duration) {
        self.cx.executor().advance_clock(time);
        self.settle();
    }

    fn press(&mut self, key: &str) {
        self.update(|window, cx| window.press(key, cx));
        self.settle();
    }

    fn input(&mut self, text: &str) {
        self.update(|window, cx| window.input(text, cx));
        self.settle();
    }

    fn click(&mut self, id: impl Into<gpui_kit::ElementId>) {
        let id = id.into();
        self.update(|window, cx| window.click(id, cx));
        self.settle();
    }

    /// Troca o texto inteiro de um campo da edição.
    fn fill(&mut self, id: &'static str, text: &str) {
        self.click(id);
        self.press("ctrl-a");
        self.input(text);
    }

    fn find(&mut self, id: impl Into<gpui_kit::ElementId>) -> Option<ElementSnapshot> {
        let id = id.into();
        self.update(|window, _| window.try_find(id))
    }

    fn label(&mut self, id: &'static str) -> String {
        self.find(id).unwrap_or_else(|| panic!("{id} não está na tela")).label().unwrap_or_default().to_owned()
    }

    fn has(&mut self, id: &'static str) -> bool {
        self.find(id).is_some()
    }

    fn calls(&self, method: &str) -> Vec<Value> {
        self.vault.log.iter().filter(|(m, _)| m == method).map(|(_, p)| p.clone()).collect()
    }

    fn item(&self, id: &str) -> Value {
        self.vault.items.iter().find(|(_, i)| i["id"] == id).expect("item no cofre").1.clone()
    }

    fn titles(&self) -> Vec<String> {
        self.read(|s| s.listed.iter().map(|i| i.title.clone()).collect())
    }

    fn toast(&mut self) -> String {
        self.label("toast")
    }

    fn everything(&mut self) -> Vec<ElementSnapshot> {
        [
            Role::Button,
            Role::TextInput,
            Role::PasswordInput,
            Role::MultilineTextInput,
            Role::SearchInput,
            Role::Switch,
            Role::Slider,
            Role::Label,
            Role::Heading,
            Role::ListBoxOption,
            Role::ListItem,
            Role::MenuItem,
            Role::Status,
            Role::Alert,
        ]
        .into_iter()
        .flat_map(|role| self.update(|window, _| window.find_all_by_role(role)))
        .collect()
    }
}

// 5.1: desbloqueio e estados.

fn locked() -> FakeVault {
    let mut vault = FakeVault::new();
    vault.status = json!({ "locked": true, "accounts": 1, "background_app": "current" });
    vault
}

#[gpui_kit::test]
fn a_locked_vault_shows_only_the_unlock_form(cx: &mut TestAppContext) {
    let mut s = Screen::with(cx, locked());
    assert_eq!(s.label("locked-title"), "Cofre travado");
    assert_eq!(s.label("account-email"), "maria@exemplo.com");
    assert_eq!(s.label("account-server"), "cofre.example");
    assert!(!s.has("nav-all") && !s.has("unlock-quick") && !s.has("unlock-show-key"));
    // O teclado já está no campo.
    s.input("errada");
    s.press("enter");
    assert_eq!(s.calls("unlock"), [json!({ "password": "errada" })]);
    assert_eq!(s.label("unlock-error"), "Senha mestra incorreta. Tente de novo.");
    s.vault.status["locked"] = json!(false);
    s.notify("unlocked");
    assert!(s.has("nav-all") && !s.has("unlock-password"));
}

#[gpui_kit::test]
fn the_other_methods_show_up_when_available(cx: &mut TestAppContext) {
    let mut vault = locked();
    vault.status["quick_unlock"] = json!(true);
    vault.status["security_key"] = json!({ "enrolled": true });
    let mut s = Screen::with(cx, vault);
    assert!(s.has("unlock-quick") && s.has("unlock-show-key"));
}

#[gpui_kit::test]
fn each_missing_piece_says_what_to_do(cx: &mut TestAppContext) {
    let mut vault = FakeVault::new();
    vault.status["accounts"] = json!(0);
    vault.status["locked"] = json!(true);
    let mut s = Screen::with(cx, vault);
    assert_eq!(s.label("message-title"), "Entre numa conta para usar o omapasswd");
    s.click("open-current");
    assert!(s.system.opened.load(Ordering::SeqCst));

    s.event(Event::Disconnected);
    assert_eq!(s.label("message-title"), "O serviço local não está respondendo");
    s.click("start-service");
    assert!(s.system.service_started.load(Ordering::SeqCst));

    s.vault.status = json!({ "locked": true, "accounts": 1 });
    s.event(Event::Connected);
    assert_eq!(s.label("message-title"), "Atualize o omapasswd");

    s.vault.status = locked().status;
    s.event(Event::Connected);
    assert!(s.has("unlock-password"), "volta sozinho");
}

#[gpui_kit::test]
fn a_service_that_never_answers_is_reported(cx: &mut TestAppContext) {
    let mut s = Screen::new(cx);
    // Uma janela nova, antes da primeira conexão.
    let state = s.cx.update(|cx| cx.new(|_| AppState::new(Scope::Window, None)));
    s.state = state.clone();
    let system = s.system.clone();
    (s.window, s.view) = Screen::open(&mut s.cx, &state, &system);
    s.settle();
    assert!(!s.has("message-title"), "uma partida normal não pisca o aviso");
    s.wait(super::PATIENCE);
    assert_eq!(s.label("message-title"), "O serviço local não está respondendo");
}

#[gpui_kit::test]
fn locking_or_losing_the_service_clears_everything(cx: &mut TestAppContext) {
    let mut s = Screen::viewing(cx, "GitHub");
    s.click("edit");
    s.fill("edit-title", "Outro");
    assert!(s.read(Store::has_changes));
    s.vault.status = locked().status;
    s.notify("locked");
    assert!(s.has("unlock-password") && !s.has("edit-title") && !s.has("item-list"));
    assert!(s.read(|store| store.edit.is_none() && store.listed.is_empty()));

    s.vault.status = FakeVault::new().status;
    s.notify("unlocked");
    s.open_item("GitHub");
    s.event(Event::Disconnected);
    assert!(!s.has("detail-title") && s.has("message-title"));
}

#[gpui_kit::test]
fn an_unreachable_server_leaves_the_vault_usable(cx: &mut TestAppContext) {
    let mut s = Screen::new(cx);
    assert_eq!(s.label("sync-state"), "Sincronizado");
    s.event(Event::Notification { method: "synced".into(), params: json!([{ "error": "x", "offline": true }]) });
    assert_eq!(s.read(|s| s.sync), SyncState::Offline);
    assert_eq!(s.label("sync-state"), "Sem conexão");
    s.open_item("GitHub");
    assert_eq!(s.label("detail-title"), "GitHub");
}

// 5.2: barra lateral e lista.

#[gpui_kit::test]
fn filters_count_and_search_inside_themselves(cx: &mut TestAppContext) {
    let mut s = Screen::new(cx);
    assert_eq!(s.label("nav-all"), "Todos os itens, 7");
    assert_eq!(s.label("nav-login"), "Logins, 4");
    assert_eq!(s.label("nav-vault-1"), "Família, compartilhado, 2");
    assert_eq!(s.titles()[..3], ["Banco Exemplo", "Cartão do banco", "GitHub"], "em ordem alfabética");
    s.press("ctrl-f");
    s.input("banco");
    assert_eq!(s.titles(), ["Banco Exemplo", "Cartão do banco"]);
    s.click("nav-login");
    assert_eq!(s.titles(), ["Banco Exemplo"], "a busca vale dentro do filtro");
    assert_eq!(s.label("list-count"), "1");
    s.click("nav-vault-1");
    assert!(s.titles().is_empty());
    s.press("ctrl-f");
    s.press("backspace");
    assert_eq!(s.titles(), ["Jogos", "Wi-Fi de casa"]);
}

#[gpui_kit::test]
fn an_empty_category_says_so(cx: &mut TestAppContext) {
    let mut s = Screen::new(cx);
    assert_eq!(s.label("nav-identity"), "Identidades, 0");
    s.click("nav-identity");
    assert_eq!(s.label("list-empty"), "Nenhum item aqui.");
}

#[gpui_kit::test]
fn the_keyboard_browses_and_opens(cx: &mut TestAppContext) {
    let mut s = Screen::new(cx);
    // A lista já está com o teclado ao abrir.
    s.press("down");
    s.press("down");
    assert!(!s.has("detail-title"), "as setas só percorrem");
    s.press("enter");
    assert_eq!(s.label("detail-title"), "GitHub");
    // E da busca também.
    s.press("ctrl-f");
    s.input("o");
    s.press("down");
    s.press("enter");
    let second = s.titles()[1].clone();
    assert_eq!(s.label("detail-title"), second);
}

#[gpui_kit::test]
fn two_thousand_items_only_draw_what_is_visible(cx: &mut TestAppContext) {
    let mut vault = FakeVault::new();
    vault.items =
        (0..2000).map(|n| ("p".to_owned(), login(&format!("i{n}"), &format!("Item {n:04}"), "u", "x.com"))).collect();
    let mut s = Screen::with(cx, vault);
    let rows = |s: &mut Screen| s.update(|window, _| window.find_all_by_role(Role::ListBoxOption)).len();
    assert!((1..40).contains(&rows(&mut s)), "{} linhas", rows(&mut s));
    s.press("end");
    assert!(s.find(("item", 1999usize)).is_some() && rows(&mut s) < 40);
    s.press("ctrl-f");
    // O melhor de cinco: uma pausa da máquina não é demora do app. Vários
    // quadros e a busca de mentira contam no tempo.
    let took = (0..5).map(|_| {
        s.press("ctrl-a");
        s.input("9");
        s.press("ctrl-a");
        let start = Instant::now();
        s.input("1234");
        let took = start.elapsed();
        assert_eq!(s.titles(), ["Item 1234"]);
        took
    });
    let took = took.min().unwrap();
    assert!(took < Duration::from_millis(100), "{took:?}");
}

// 5.3: detalhe.

#[gpui_kit::test]
fn secrets_stay_hidden_until_asked(cx: &mut TestAppContext) {
    let mut s = Screen::viewing(cx, "GitHub");
    assert_eq!(s.label("detail-meta"), "Login · cofre Pessoal");
    assert_eq!(s.label("field-data-password"), "Oculto");
    assert_eq!(s.label("strength"), "Forte · 24 caracteres");
    assert_eq!(s.label("field-totp"), "057 547");
    assert_eq!(s.label("field-data-urls-1-url"), "gist.github.com");
    assert_eq!(s.label("field-fields-0-value"), "Oculto");
    assert_eq!(s.label("alert-none"), "Nenhum problema encontrado pela Watchtower.");
    assert_eq!(s.label("recovery-codes"), "Códigos de recuperação: 1 de 2 sem uso");
    assert!(s.calls("get").iter().all(|p| p["reveal"] != true), "nada de segredo sem pedir");
    let reveal = s.update(|window, _| window.find_all_by_label("Mostrar senha"));
    assert_eq!(reveal.len(), 1);
    s.click(("reveal", 1usize));
    assert_eq!(s.label("field-data-password"), PASSWORD);
    assert_eq!(s.label("field-fields-0-value"), "Oculto", "só o pedido");
    // Outro item, e a volta: tudo oculto.
    s.open_item("Banco Exemplo");
    assert_eq!(s.label("field-data-password"), "Oculto");
    s.open_item("GitHub");
    assert_eq!(s.label("field-data-password"), "Oculto");
}

#[gpui_kit::test]
fn copying_goes_through_the_service(cx: &mut TestAppContext) {
    let mut s = Screen::viewing(cx, "GitHub");
    s.press("ctrl-c");
    let copied = |field: &str| json!({ "vault_id": "p", "item_id": "gh", "field": field });
    assert_eq!(s.calls("copy"), [copied("password")]);
    assert_eq!(s.toast(), "Senha: copiado. A área de transferência é limpa em 30 s.");
    assert_eq!(s.label("field-data-password"), "Oculto");
    s.press("ctrl-shift-c");
    s.press("ctrl-alt-c");
    assert_eq!(s.calls("copy")[1..], [copied("username"), copied("totp")]);
    s.wait(super::TOAST);
    assert!(!s.has("toast"));
    s.open_item("Banco Exemplo");
    s.press("ctrl-alt-c");
    assert_eq!(s.toast(), "Banco Exemplo não tem nada em “Código 2FA”.");
}

#[gpui_kit::test]
fn a_leaked_password_leads_to_the_edit(cx: &mut TestAppContext) {
    let mut vault = FakeVault::new();
    let item = vault.summary("p", &login("banco", "Banco Exemplo", "maria.silva", "banco.example"));
    vault.watchtower["breached"] = json!([item]);
    let mut s = Screen::with(cx, vault);
    assert_eq!(s.label("nav-watchtower"), "Watchtower, 1");
    let row = s.update(|window, _| window.find(("item", 0usize)).label().unwrap().to_owned());
    assert_eq!(row, "Banco Exemplo, maria.silva, senha em um vazamento");
    s.open_item("Banco Exemplo");
    assert_eq!(s.label("alert-breached"), "Esta senha apareceu em um vazamento conhecido.");
    s.click("alert-breached-change");
    assert!(s.has("edit-title"));
}

#[gpui_kit::test]
fn an_expired_code_is_replaced(cx: &mut TestAppContext) {
    let mut s = Screen::viewing(cx, "GitHub");
    assert_eq!(s.calls("totp").len(), 1);
    s.state.update(&mut s.cx, |state, _| state.store.totp.as_mut().unwrap().expires_at = 0);
    s.wait(Duration::from_secs(4));
    assert_eq!(s.calls("totp").len(), 2);
}

// 5.4: criar, editar e favoritar.

#[gpui_kit::test]
fn changing_the_title_keeps_all_the_rest(cx: &mut TestAppContext) {
    let mut s = Screen::viewing(cx, "GitHub");
    s.click("edit");
    s.fill("edit-title", "GitHub do trabalho");
    s.click("save");
    let mut expected = full();
    expected["title"] = json!("GitHub do trabalho");
    assert_eq!(s.item("gh"), expected);
    assert_eq!(s.label("detail-title"), "GitHub do trabalho");
}

#[gpui_kit::test]
fn every_field_can_be_edited_and_cleared(cx: &mut TestAppContext) {
    let mut s = Screen::viewing(cx, "GitHub");
    s.click("edit");
    s.fill("edit-data-username", "ana");
    s.fill("edit-data-password", "nova-senha");
    s.fill("edit-data-urls-0-url", "github.example");
    s.click("edit-data-totp");
    s.press("ctrl-a");
    s.press("backspace");
    s.press("ctrl-s");
    let mut expected = full();
    expected["data"]["username"] = json!("ana");
    expected["data"]["password"] = json!("nova-senha");
    expected["data"]["urls"][0]["url"] = json!("github.example");
    expected["data"]["totp"] = Value::Null;
    assert_eq!(s.item("gh"), expected);
}

#[gpui_kit::test]
fn cards_and_networks_keep_their_format(cx: &mut TestAppContext) {
    let mut s = Screen::viewing(cx, "Cartão do banco");
    assert_eq!(s.label("field-data-number"), "Oculto");
    s.click("edit");
    s.fill("edit-data-number", "5555 5555 5555 4444");
    s.click("save");
    assert_eq!(s.item("cartao")["data"]["number"], "5555555555554444");
    s.open_item("Wi-Fi de casa");
    assert_eq!(s.label("field-data-security"), "WPA3");
    s.click("edit");
    s.click("security-open");
    s.click("save");
    let network = s.item("casa")["data"].clone();
    assert_eq!((&network["security"], &network["hidden"]), (&json!("open"), &json!(true)));
}

#[gpui_kit::test]
fn new_items_go_to_a_vault_that_accepts_them(cx: &mut TestAppContext) {
    let mut s = Screen::new(cx);
    for (filter, kind, vault) in
        [("nav-all", "login", "p"), ("nav-vault-1", "card", "f"), ("nav-vault-2", "identity", "p")]
    {
        s.click(filter);
        s.press("ctrl-n");
        s.click(kind);
        s.input(&format!("Novo {kind}"));
        s.click("save");
        let (at, item) = s.vault.items.last().unwrap().clone();
        assert_eq!(
            (at.as_str(), &item["title"], &item["data"]["type"]),
            (vault, &json!(format!("Novo {kind}")), &json!(kind))
        );
        assert_eq!(s.label("detail-title"), format!("Novo {kind}"));
    }
}

#[gpui_kit::test]
fn an_item_needs_a_title(cx: &mut TestAppContext) {
    let mut s = Screen::new(cx);
    s.click("new-item");
    s.click("secure_note");
    s.click("save");
    assert_eq!(s.label("edit-problem"), "Dê um título ao item.");
    assert!(s.calls("item.save").is_empty());
}

#[gpui_kit::test]
fn favorites_change_only_the_star(cx: &mut TestAppContext) {
    let mut s = Screen::viewing(cx, "GitHub");
    s.click("favorite");
    let mut expected = full();
    expected["favorite"] = json!(true);
    assert_eq!(s.item("gh"), expected);
    s.notify("vaults_changed");
    assert_eq!(s.label("favorite"), "Tirar dos favoritos");
    assert_eq!(s.label("nav-favorites"), "Favoritos, 1");
}

#[gpui_kit::test]
fn a_read_only_vault_has_no_way_to_change_items(cx: &mut TestAppContext) {
    let mut s = Screen::viewing(cx, "Só leitura");
    for id in ["edit", "favorite", "trash"] {
        assert!(!s.has(id), "{id}");
    }
    let edit = |s: &mut Store| [s.start_edit(), s.toggle_favorite(), s.trash()].concat_len();
    assert_eq!(s.state.update(&mut s.cx, |state, _| edit(&mut state.store)), 0);
    s.press("ctrl-c");
    assert_eq!(s.calls("copy").len(), 1, "mas copiar, sim");
}

trait ConcatLen {
    fn concat_len(self) -> usize;
}
impl<const N: usize> ConcatLen for [Vec<crate::store::Call>; N] {
    fn concat_len(self) -> usize {
        self.iter().map(Vec::len).sum()
    }
}

// 5.5: conflitos, falhas, descarte e desfazer.

#[gpui_kit::test]
fn my_version_wins_only_in_the_fields_i_changed(cx: &mut TestAppContext) {
    let mut s = Screen::viewing(cx, "GitHub");
    s.click("edit");
    s.fill("edit-data-password", "minha");
    s.vault.find(&json!({ "vault": "p", "item": "gh" })).unwrap().1["notes"] = json!("do outro app");
    s.click("save");
    assert_eq!(s.label("edit-problem"), "Este item mudou em outro lugar depois que você começou a editar.");
    assert!(s.calls("item.save").is_empty(), "nada gravado sem escolha");
    s.click("keep-mine");
    let mut expected = full();
    expected["data"]["password"] = json!("minha");
    expected["notes"] = json!("do outro app");
    assert_eq!(s.item("gh"), expected);
    assert!(!s.has("edit-title"));
}

#[gpui_kit::test]
fn the_new_version_can_be_seen_instead(cx: &mut TestAppContext) {
    let mut s = Screen::viewing(cx, "GitHub");
    s.click("edit");
    s.fill("edit-title", "Meu");
    s.vault.find(&json!({ "vault": "p", "item": "gh" })).unwrap().1["title"] = json!("Do outro app");
    s.click("save");
    s.click("see-theirs");
    assert_eq!(s.label("detail-title"), "Do outro app");
    assert!(s.calls("item.save").is_empty());
}

#[gpui_kit::test]
fn using_an_item_elsewhere_is_not_a_conflict(cx: &mut TestAppContext) {
    let mut s = Screen::viewing(cx, "GitHub");
    s.click("edit");
    s.fill("edit-title", "Meu");
    let item = &mut s.vault.find(&json!({ "vault": "p", "item": "gh" })).unwrap().1;
    (item["use_count"], item["last_used_at"]) = (json!(9), json!(99));
    s.click("save");
    let saved = s.item("gh");
    assert_eq!((&saved["title"], &saved["use_count"]), (&json!("Meu"), &json!(9)));
}

#[gpui_kit::test]
fn an_item_deleted_meanwhile_can_be_saved_as_new(cx: &mut TestAppContext) {
    let mut s = Screen::viewing(cx, "GitHub");
    s.click("edit");
    s.fill("edit-title", "Salvo de novo");
    s.vault.items.remove(0);
    s.notify("vaults_changed");
    assert!(s.has("edit-title"), "a edição continua");
    s.click("save");
    assert_eq!(s.label("edit-problem"), "Este item foi apagado em outro lugar.");
    s.click("save-as-new");
    let (_, saved) = s.vault.items.last().unwrap().clone();
    assert_ne!(saved["id"], "gh");
    assert_eq!((&saved["title"], &saved["attachments"]), (&json!("Salvo de novo"), &json!([])));
    assert_eq!(saved["data"], full()["data"]);
}

#[gpui_kit::test]
fn an_item_deleted_meanwhile_can_be_let_go(cx: &mut TestAppContext) {
    let mut s = Screen::viewing(cx, "GitHub");
    s.click("edit");
    s.fill("edit-title", "x");
    s.vault.items.remove(0);
    s.click("save");
    s.click("drop-edit");
    assert!(!s.has("edit-title") && s.has("detail-empty"));
    assert!(s.calls("item.save").is_empty());
}

#[gpui_kit::test]
fn a_refused_save_keeps_what_was_typed(cx: &mut TestAppContext) {
    let mut s = Screen::viewing(cx, "GitHub");
    s.click("edit");
    s.fill("edit-title", "Digitado");
    s.vault.refuse_saves = Some(error(codes::DENIED, "você só tem permissão de leitura neste cofre"));
    s.click("save");
    assert_eq!(s.label("edit-problem"), "Você só tem permissão de leitura neste cofre.");
    assert_eq!(s.read(|s| s.edit.as_ref().unwrap().value(fields::TITLE).to_owned()), "Digitado");
    s.vault.refuse_saves = None;
    s.click("save");
    assert_eq!(s.item("gh")["title"], "Digitado");
}

#[gpui_kit::test]
fn leaving_an_edit_asks_first(cx: &mut TestAppContext) {
    let mut s = Screen::viewing(cx, "GitHub");
    s.click("edit");
    s.open_item("Banco Exemplo");
    assert_eq!(s.label("detail-title"), "Banco Exemplo", "sem mudança, sem pergunta");

    s.open_item("GitHub");
    s.click("edit");
    s.fill("edit-title", "Outro");
    s.open_item("Banco Exemplo");
    assert_eq!(s.label("dialog-title"), "Descartar esta edição?");
    s.press("escape");
    assert!(!s.has("dialog-title") && s.has("edit-title"));
    s.press("escape");
    s.click("keep-editing");
    assert!(s.read(Store::has_changes));

    // Encerrar o app também pergunta, e a confirmação encerra.
    let view = s.view.clone();
    assert!(!view.update(&mut s.cx, |view, cx| view.may_close(cx)));
    s.settle();
    s.click("discard");
    assert!(s.read(|s| s.quitting && s.edit.is_none()));
    assert!(s.calls("item.save").is_empty());
}

#[gpui_kit::test]
fn an_edit_survives_closing_the_window(cx: &mut TestAppContext) {
    let mut s = Screen::viewing(cx, "GitHub");
    s.click("edit");
    s.fill("edit-title", "Pela metade");
    s.update(|window, _| window.remove_window());
    let (state, system) = (s.state.clone(), s.system.clone());
    (s.window, s.view) = Screen::open(&mut s.cx, &state, &system);
    s.settle();
    assert_eq!(s.label("edit-heading"), "Pela metade");
    s.click("save");
    assert_eq!(s.item("gh")["title"], "Pela metade");
}

#[gpui_kit::test]
fn deleting_can_be_undone(cx: &mut TestAppContext) {
    let mut s = Screen::viewing(cx, "GitHub");
    s.click("trash");
    assert_eq!(s.toast(), "GitHub foi para a lixeira.");
    assert!(!s.titles().contains(&"GitHub".to_owned()) && s.has("detail-empty"));
    s.click("toast-undo");
    s.notify("vaults_changed");
    assert_eq!(s.item("gh"), full());
    assert_eq!(s.label("detail-title"), "GitHub");
    assert!(s.titles().contains(&"GitHub".to_owned()));
}

// 5.6: gerador.

#[gpui_kit::test]
fn the_generator_fills_the_password(cx: &mut TestAppContext) {
    let mut s = Screen::viewing(cx, "GitHub");
    s.click("edit");
    s.click("generate");
    assert_eq!(s.calls("generate"), [json!({ "kind": "password", "length": 20, "symbols": true })]);
    assert_eq!(s.label("generated"), "#".repeat(20));
    s.click("generator-symbols");
    assert_eq!(s.label("generated"), "a".repeat(20));
    s.click("generate-words");
    assert_eq!(s.label("generated"), "lago-lago-lago-lago");
    assert!(!s.has("generator-symbols"), "símbolos não valem para a frase");
    s.click("generate-characters");
    s.click("generator-use");
    assert!(s.read(|s| s.generated.is_none()));
    s.click("save");
    assert_eq!(s.item("gh")["data"]["password"], "a".repeat(20));
}

#[gpui_kit::test]
fn the_length_follows_the_slider(cx: &mut TestAppContext) {
    let mut s = Screen::viewing(cx, "GitHub");
    s.click("edit");
    s.click("generate");
    // Tab até o controle: gerar outra, os dois modos e ele.
    for _ in 0..8 {
        if s.update(|window, _| window.find_all_by_role(Role::Slider)).iter().any(|e| e.focused() == Some(true)) {
            break;
        }
        s.press("tab");
    }
    s.press("right");
    assert_eq!(s.calls("generate").last().unwrap()["length"], 21);
    s.press("escape");
    assert!(!s.has("generated"));
    assert!(!s.read(Store::has_changes), "cancelar não muda a senha");
}

// 5.7: Watchtower.

#[gpui_kit::test]
fn alerts_are_counted_fixed_and_ignored(cx: &mut TestAppContext) {
    let mut vault = FakeVault::new();
    let at = |v: &FakeVault, n: usize| v.summary(&v.items[n].0, &v.items[n].1);
    vault.watchtower["reused"] = json!([{ "total": 2, "items": [at(&vault, 0), at(&vault, 3)] }]);
    vault.watchtower["no_2fa"] = json!([at(&vault, 6)]);
    let mut s = Screen::with(cx, vault);
    s.click("nav-watchtower");
    let counts = ["count-breached", "count-reused", "count-weak", "count-no-2fa"].map(|id| s.label(id));
    assert_eq!(counts, ["0", "2", "0", "1"]);
    assert!(!s.has("fix-no-2fa-0"), "cofre só de leitura");

    let before = s.vault.watchtower.clone();
    s.vault.watchtower["reused"] = json!([]);
    s.click("ignore-reused-0");
    assert_eq!(s.calls("watchtower.ignore"), [json!({ "vault": "p", "item": "gh", "ignored": true })]);
    assert_eq!((s.toast().as_str(), s.label("count-reused").as_str()), ("Alerta ignorado.", "0"));
    s.vault.watchtower = before;
    s.click("toast-undo");
    assert_eq!(s.calls("watchtower.ignore")[1]["ignored"], false);
    assert_eq!(s.label("count-reused"), "2");

    // Checar pede as faixas de novo.
    s.click("check");
    assert_eq!(s.calls("watchtower.check"), [json!({ "force": true })]);
    assert_eq!(s.toast(), "Checagem concluída.");

    s.click("fix-reused-1");
    assert_eq!(s.label("edit-heading"), "Jogos");
    assert_eq!(s.read(|s| s.page), Page::Items);
}

#[gpui_kit::test]
fn alerts_carry_what_the_list_uses_for_the_icon(cx: &mut TestAppContext) {
    let mut vault = FakeVault::new();
    vault.watchtower["weak"] = json!([vault.summary("p", &full())]);
    let s = Screen::with(cx, vault);
    s.read(|s| {
        let alert = &s.watchtower.as_ref().unwrap().group(Group::Weak)[0];
        let listed = s.listed.iter().find(|i| i.key == alert.key).unwrap();
        assert_eq!((&alert.kind, &alert.title, &alert.site), (&listed.kind, &listed.title, &listed.site));
    });
}

// 5.8: configurações.

#[gpui_kit::test]
fn a_change_here_does_not_undo_one_made_there(cx: &mut TestAppContext) {
    let mut s = Screen::new(cx);
    s.click("open-settings");
    // O outro app liga uma opção, e o aviso ainda não chegou.
    s.vault.settings["quick_unlock"] = json!(true);
    s.click("breach_check");
    let mut expected = settings();
    (expected["quick_unlock"], expected["breach_check"]) = (json!(true), json!(false));
    assert_eq!(s.vault.settings, expected);
    s.vault.settings["tray"] = json!(false);
    s.notify("settings_changed");
    s.click("lan_compare");
    (expected["tray"], expected["lan_compare"]) = (json!(false), json!(false));
    assert_eq!(s.vault.settings, expected);
}

#[gpui_kit::test]
fn quick_changes_do_not_overwrite_each_other(cx: &mut TestAppContext) {
    let mut s = Screen::new(cx);
    // As duas antes de qualquer resposta.
    s.state.update(&mut s.cx, |state, cx| {
        state.act(cx, |store| store.set("tray", json!(false)));
        state.act(cx, |store| store.set("auto_lock_minutes", json!(5)));
    });
    s.settle();
    assert_eq!((&s.vault.settings["tray"], &s.vault.settings["auto_lock_minutes"]), (&json!(false), &json!(5)));
}

#[gpui_kit::test]
fn a_value_outside_the_list_shows_as_it_is(cx: &mut TestAppContext) {
    let mut vault = FakeVault::new();
    vault.settings["auto_lock_minutes"] = json!(17);
    let mut s = Screen::with(cx, vault);
    s.click("open-settings");
    assert_eq!(s.label("auto_lock_minutes"), "Travar por inatividade: 17 minutos");
    s.click("tray");
    assert_eq!(s.vault.settings["auto_lock_minutes"], 17, "fica como está");
    s.click("auto_lock_minutes");
    s.press("down");
    s.press("enter");
    assert_eq!(s.vault.settings["auto_lock_minutes"], 30, "a seguinte à atual");
    assert_eq!(s.label("auto_lock_minutes"), "Travar por inatividade: 30 minutos");
}

#[gpui_kit::test]
fn the_theme_and_autostart_are_kept_by_the_system(cx: &mut TestAppContext) {
    let mut s = Screen::new(cx);
    s.click("open-settings");
    s.click("theme-dark");
    assert_eq!(s.system.theme(), ThemePreference::Dark);
    s.click("autostart");
    assert!(s.system.enabled());
    s.click("background-next");
    assert_eq!(s.vault.settings["background_app"], "next");
    assert_eq!(s.read(|s| s.handed_over), 0);
    s.click("background-current");
    assert_eq!(s.vault.settings["background_app"], "current");
    assert_eq!(s.read(|s| s.handed_over), 1);
}

// 5.9: funções do app atual.

#[gpui_kit::test]
fn what_is_not_here_leads_to_the_current_app(cx: &mut TestAppContext) {
    let mut s = Screen::viewing(cx, "GitHub");
    let go = |s: &mut Screen, id: &'static str, title: &str| {
        s.system.opened.store(false, Ordering::SeqCst);
        // O fim das Configurações fica abaixo da dobra.
        while s.find(id).is_some_and(|e| !e.visible()) {
            s.update(|window, cx| window.scroll("settings", ScrollDelta::Pixels(point(px(0.), px(-200.))), cx));
            s.settle();
        }
        s.click(id);
        assert_eq!(s.label("dialog-title"), title, "{id}");
        s.click("open-current");
        assert!(s.system.opened.load(Ordering::SeqCst), "{id}");
        assert!(!s.has("dialog-title"));
    };
    assert_eq!(s.label("attachments"), "2 anexos");
    go(&mut s, "attachments-open", "Anexos");
    go(&mut s, "recovery-codes-open", "Códigos de recuperação");
    go(&mut s, "history", "Histórico do item");
    go(&mut s, "nav-integrity", "Integridade");
    go(&mut s, "nav-trash", "Lixeira");
    go(&mut s, "nav-import", "Importar e backup");
    go(&mut s, "nav-wifi", "Wi-Fi");
    s.click("open-settings");
    go(&mut s, "more-devices", "Dispositivos");
    go(&mut s, "more-keys", "Chaves de segurança");
    go(&mut s, "more-accounts", "Contas");
    go(&mut s, "more-vaults", "Criar e renomear cofres");
    go(&mut s, "more-members", "Membros dos cofres");
    s.press("ctrl-n");
    go(&mut s, "ssh_key", "Nova chave SSH");
}

#[gpui_kit::test]
fn a_missing_current_app_is_explained(cx: &mut TestAppContext) {
    let mut s = Screen::new(cx);
    s.system.current_app_missing.store(true, Ordering::SeqCst);
    s.click("nav-integrity");
    s.click("open-current");
    assert_eq!(s.label("current-error"), "O app atual não abriu: omapasswd-gui: não encontrado");
}

// 5.10: atalhos e acessibilidade.

#[gpui_kit::test]
fn the_question_mark_lists_the_shortcuts(cx: &mut TestAppContext) {
    let mut s = Screen::new(cx);
    s.press("?");
    assert_eq!(s.label("dialog-title"), "Atalhos do teclado");
    s.press("escape");
    assert!(!s.has("dialog-title"));
    // Num campo, é só um caractere.
    s.press("ctrl-f");
    s.press("?");
    assert!(!s.has("dialog-title"));
    s.press("ctrl-l");
    assert_eq!(s.calls("lock").len(), 1);
}

#[gpui_kit::test]
fn selected_text_wins_over_the_password(cx: &mut TestAppContext) {
    let mut s = Screen::viewing(cx, "GitHub");
    s.press("ctrl-f");
    s.input("git");
    s.press("ctrl-a");
    s.press("ctrl-c");
    assert!(s.calls("copy").is_empty());
    let copied = s.cx.read_from_clipboard().and_then(|c| c.text());
    assert_eq!(copied.as_deref(), Some("git"));
}

#[gpui_kit::test]
fn a_dialog_keeps_the_keyboard(cx: &mut TestAppContext) {
    let mut s = Screen::new(cx);
    // As setas dão a volta no menu, sem sair dele.
    s.press("ctrl-n");
    let on = |s: &mut Screen| fields::KINDS.iter().position(|(kind, _)| s.find(*kind).unwrap().focused() == Some(true));
    let first = on(&mut s).unwrap_or_else(|| {
        s.press("down");
        on(&mut s).expect("a seta entra no menu")
    });
    assert_eq!(first, 0);
    s.press("up");
    assert_eq!(on(&mut s), Some(fields::KINDS.len() - 1));
    s.press("down");
    assert_eq!(on(&mut s), Some(0));
    s.press("escape");
    assert!(!s.has("login"));
    s.click("nav-integrity");
    for _ in 0..6 {
        s.press("tab");
        let inside = s.find("open-current").and_then(|e| e.focused()) == Some(true)
            || s.find("dialog-close").and_then(|e| e.focused()) == Some(true);
        assert!(inside, "o Tab não sai do diálogo");
    }
}

#[gpui_kit::test]
fn every_control_has_a_name_and_no_secret_leaks(cx: &mut TestAppContext) {
    let mut s = Screen::viewing(cx, "GitHub");
    let check = |s: &mut Screen, place: &str| {
        let all = s.everything();
        assert!(all.len() > 5, "{place}: {} elementos", all.len());
        for e in all {
            let name = e.label().unwrap_or_default();
            assert!(!name.trim().is_empty(), "{place}: {e:?} sem nome");
            for secret in [PASSWORD, "ghp-segredo", "JBSWY3DPEHPK3PXP", "4111111111114242"] {
                assert!(!format!("{e:?}").contains(secret), "{place}: {name} mostra um segredo");
            }
        }
    };
    check(&mut s, "detalhe");
    s.click("edit");
    check(&mut s, "edição");
    s.press("escape");
    s.press("?");
    check(&mut s, "atalhos");
    s.press("escape");
    s.click("nav-watchtower");
    check(&mut s, "watchtower");
    s.click("open-settings");
    check(&mut s, "configurações");
}

#[gpui_kit::test]
fn both_themes_draw_every_screen(cx: &mut TestAppContext) {
    let mut s = Screen::viewing(cx, "GitHub");
    s.cx.update(|cx| theme::apply(ThemePreference::Dark, false, cx));
    s.settle();
    assert!(s.cx.update(|cx| cx.theme().mode.is_dark()));
    assert!(s.has("detail-title"));
}
