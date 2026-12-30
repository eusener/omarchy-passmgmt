//! O cliente e o estado contra um daemon falso, com threads e sockets de verdade.

mod support;

use std::sync::{Arc, mpsc};
use std::time::{Duration, Instant};

use futures_executor::block_on;
use omapasswd_next_ui::ipc::{Client, DISCONNECTED, Event, Reply};
use omapasswd_next_ui::store::{Call, Intent, ItemKey, Link, Store, SyncState, Ticket};
use serde_json::{Value, json};
use support::FakeDaemon;

fn next(events: &async_channel::Receiver<Event>) -> Event {
    let start = Instant::now();
    loop {
        if let Ok(event) = events.try_recv() {
            return event;
        }
        assert!(start.elapsed() < Duration::from_secs(3), "nenhum aviso");
        std::thread::sleep(Duration::from_millis(5));
    }
}

#[test]
fn answers_may_come_out_of_order_with_notifications_in_between() {
    let daemon = FakeDaemon::new();
    daemon.set("a", json!(1));
    daemon.set("b", json!(2));
    daemon.fail("c", -32006, "não achei");
    daemon.hold("a");
    let (client, events) = Client::start(Arc::new(daemon.clone()));
    assert_eq!(next(&events), Event::Connected);
    let slow = client.call("a", Value::Null);
    assert_eq!(block_on(client.call("b", Value::Null)), Ok(json!(2)));
    daemon.notify("locked", json!({ "reason": "x" }));
    assert_eq!(next(&events), Event::Notification { method: "locked".into(), params: json!({ "reason": "x" }) });
    assert_eq!(block_on(client.call("c", Value::Null)).unwrap_err().message, "não achei");
    daemon.release("a");
    assert_eq!(block_on(slow), Ok(json!(1)));
    assert_eq!(daemon.calls("hello")[0]["role"], json!("gui"));
}

#[test]
fn a_restarted_daemon_is_found_again() {
    let daemon = FakeDaemon::new();
    daemon.hold("a");
    let (client, events) = Client::start(Arc::new(daemon.clone()));
    assert_eq!(next(&events), Event::Connected);
    let lost = client.call("a", Value::Null);
    daemon.restart(true);
    assert_eq!(block_on(lost).unwrap_err().code, DISCONNECTED, "quem esperava recebe o erro");
    assert_eq!(next(&events), Event::Disconnected);
    assert_eq!(next(&events), Event::Connected);
    assert_eq!(block_on(client.call("b", Value::Null)), Ok(Value::Null));
}

#[test]
fn without_a_daemon_calls_fail_at_once_and_it_connects_later() {
    let daemon = FakeDaemon::new();
    daemon.restart(false);
    let (client, events) = Client::start(Arc::new(daemon.clone()));
    let start = Instant::now();
    assert_eq!(block_on(client.call("a", Value::Null)).unwrap_err().code, DISCONNECTED);
    assert!(start.elapsed() < Duration::from_millis(200));
    assert!(events.try_recv().is_err());
    daemon.restart(true);
    assert_eq!(next(&events), Event::Connected);
}

type Answer = (Ticket, Reply);

/// O estado ligado ao cliente, como `AppState` faz, sem o gpui.
struct Screen {
    client: Client,
    events: async_channel::Receiver<Event>,
    answered: mpsc::Sender<Answer>,
    answers: mpsc::Receiver<Answer>,
    store: Store,
}

impl Screen {
    fn new(daemon: &FakeDaemon) -> Self {
        let (client, events) = Client::start(Arc::new(daemon.clone()));
        let (answered, answers) = mpsc::channel();
        Self { client, events, answered, answers, store: Store::default() }
    }

    fn act(&mut self, change: impl FnOnce(&mut Store) -> Vec<Call>) {
        for mut call in change(&mut self.store) {
            let (ticket, tx) = (call.ticket(), self.answered.clone());
            let reply = self.client.call(call.method, std::mem::take(&mut call.params.0));
            std::thread::spawn(move || {
                let _ = tx.send((ticket, block_on(reply)));
            });
        }
    }

    fn step(&mut self) {
        while let Ok(event) = self.events.try_recv() {
            self.act(|s| s.on_event(event));
        }
        while let Ok((ticket, reply)) = self.answers.try_recv() {
            self.act(|s| s.on_reply(ticket, reply));
        }
        std::thread::sleep(Duration::from_millis(5));
    }

    fn until(&mut self, limit: Duration, what: &str, ok: impl Fn(&Store) -> bool) {
        let start = Instant::now();
        while !ok(&self.store) {
            assert!(start.elapsed() < limit, "{what}");
            self.step();
        }
    }
}

const SECOND: Duration = Duration::from_secs(1);
const PASSWORD: &str = "cobre-Lago7";

fn item(id: &str, title: &str) -> Value {
    json!({ "vault_id": "v", "vault": "Pessoal", "id": id, "title": title, "kind": "login",
            "username": "maria", "urls": ["github.com"], "favorite": false, "has_totp": true })
}

fn unlocked() -> FakeDaemon {
    let daemon = FakeDaemon::new();
    daemon.set("status", json!({ "locked": false, "accounts": 1, "background_app": "current" }));
    daemon.set("vaults", json!([{ "vault_id": "v", "name": "Pessoal", "permission": "write", "shared": false }]));
    daemon.set("list", json!([item("i", "GitHub")]));
    daemon.set("get", json!({ "item": { "id": "i", "title": "GitHub", "data": { "password": PASSWORD } } }));
    daemon
}

fn key() -> ItemKey {
    ItemKey { vault: "v".into(), id: "i".into() }
}

/// Uma janela com o item aberto e em edição.
fn editing(daemon: &FakeDaemon) -> Screen {
    let mut screen = Screen::new(daemon);
    screen.until(SECOND * 3, "a lista chega", |s| !s.items.is_empty() && !s.vaults.is_empty());
    screen.act(|s| s.request(Intent::Select(key())));
    screen.until(SECOND, "o detalhe chega", |s| s.detail.is_some());
    screen.act(|s| s.start_edit());
    screen.until(SECOND, "a edição começa", |s| s.edit.is_some());
    assert_eq!(daemon.calls("get").last().unwrap()["reveal"], json!(true));
    screen.store.change("/title", json!("Outro"));
    assert!(screen.store.has_changes());
    screen
}

fn empty(s: &Store) -> bool {
    s.items.is_empty() && s.vaults.is_empty() && s.selected.is_none() && s.detail.is_none() && s.edit.is_none()
}

#[test]
fn locking_clears_the_screen_and_the_edit() {
    let daemon = unlocked();
    let mut screen = editing(&daemon);
    daemon.set("status", json!({ "locked": true, "accounts": 1 }));
    daemon.notify("locked", json!({ "reason": "inatividade" }));
    screen.until(SECOND, "travar limpa a tela em 1 segundo", |s| empty(s) && !s.open());
    assert!(!format!("{:?}", screen.store).contains(PASSWORD));
}

#[test]
fn losing_the_daemon_clears_the_screen_and_coming_back_reloads_it() {
    let daemon = unlocked();
    let mut screen = editing(&daemon);
    daemon.restart(false);
    screen.until(SECOND, "a conexão perdida limpa a tela", |s| s.link == Link::Down && empty(s));
    daemon.restart(true);
    screen.until(SECOND * 3, "volta sozinho", |s| s.open() && s.items.len() == 1);
    assert!(screen.store.edit.is_none(), "a edição não volta");
}

#[test]
fn an_answer_from_before_the_lock_is_dropped() {
    let daemon = unlocked();
    let mut screen = editing(&daemon);
    daemon.hold("list");
    daemon.notify("vaults_changed", Value::Null);
    let start = Instant::now();
    while daemon.calls("list").len() < 2 {
        assert!(start.elapsed() < SECOND);
        screen.step();
    }
    daemon.set("status", json!({ "locked": true, "accounts": 1 }));
    daemon.notify("locked", Value::Null);
    screen.until(SECOND, "travou", |s| !s.open());
    daemon.release("list");
    for _ in 0..40 {
        screen.step();
    }
    assert!(empty(&screen.store), "a lista atrasada não reaparece no cofre travado");
}

#[test]
fn a_change_made_elsewhere_shows_up() {
    let daemon = unlocked();
    let mut screen = editing(&daemon);
    daemon.set("list", json!([item("i", "GitHub"), item("j", "Novo")]));
    daemon.notify("vaults_changed", Value::Null);
    screen.until(SECOND * 2, "a lista muda em 2 segundos", |s| s.items.len() == 2);
    assert!(screen.store.has_changes(), "a edição em andamento continua");
    daemon.notify("synced", json!([{ "error": "x", "offline": true }]));
    screen.until(SECOND, "sem conexão com o servidor", |s| s.sync == SyncState::Offline);
    assert!(screen.store.open(), "e o cofre continua utilizável");
}

#[test]
fn undoing_a_change_by_hand_leaves_nothing_to_save() {
    let daemon = unlocked();
    let mut screen = editing(&daemon);
    screen.store.change("/title", json!("GitHub"));
    assert!(!screen.store.has_changes());
    screen.store.change("/data/password", json!("nova"));
    let edit = screen.store.edit.as_ref().unwrap();
    assert_eq!(edit.changed.0, json!({ "/data/password": "nova" }), "só o que mudou");
}
