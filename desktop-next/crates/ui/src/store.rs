//! O estado do app, sem janelas nem rede: recebe avisos e respostas do daemon e
//! devolve as chamadas a fazer. As janelas só desenham o que está aqui.

use omapasswd_proto::ipc::codes;
use serde_json::{Value, json};

use crate::ipc::{Event, Reply};
use crate::secret::{Secret, wipe};

/// A conexão com o daemon.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Link {
    /// Ainda não respondeu nenhuma vez.
    #[default]
    Connecting,
    Up,
    Down,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Status {
    pub locked: bool,
    pub accounts: i64,
    pub quick_unlock: bool,
    pub security_key: bool,
    /// O segundo plano é deste app. `None`: o omapasswd instalado é antigo demais
    /// para ter a escolha, e é preciso atualizá-lo.
    pub owns_background: Option<bool>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Vault {
    pub id: String,
    pub name: String,
    pub writable: bool,
    pub shared: bool,
}

/// Um item na lista, sem segredos.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Item {
    pub key: ItemKey,
    pub vault_name: String,
    pub title: String,
    pub kind: String,
    pub subtitle: String,
    pub site: String,
    pub favorite: bool,
    pub has_totp: bool,
}

/// O mesmo id pode existir em dois cofres.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct ItemKey {
    pub vault: String,
    pub id: String,
}

/// Uma edição em andamento: o item como estava e só os campos que mudaram.
#[derive(Debug)]
pub struct Edit {
    pub key: ItemKey,
    pub original: Secret,
    pub changed: Secret,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SyncState {
    #[default]
    Idle,
    Offline,
    Error,
}

/// A que pergunta uma resposta pertence.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Tag {
    Status,
    Vaults,
    Items,
    Detail(ItemKey),
    /// O item com os segredos, para começar a editar.
    EditSource(ItemKey),
}

#[derive(Debug)]
pub struct Call {
    pub tag: Tag,
    pub method: &'static str,
    pub params: Value,
    /// Uma resposta pedida antes de travar não vale depois.
    epoch: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Ticket {
    tag: Tag,
    epoch: u64,
}

impl Call {
    pub fn ticket(&self) -> Ticket {
        Ticket { tag: self.tag.clone(), epoch: self.epoch }
    }
}

#[derive(Debug, Default)]
pub struct Store {
    pub link: Link,
    pub status: Option<Status>,
    pub sync: SyncState,
    pub vaults: Vec<Vault>,
    pub items: Vec<Item>,
    pub selected: Option<ItemKey>,
    pub detail: Option<Secret>,
    pub edit: Option<Edit>,
    epoch: u64,
}

fn text(v: &Value, key: &str) -> String {
    v[key].as_str().unwrap_or_default().to_owned()
}

fn parse_item(v: &Value) -> Item {
    let username = text(v, "username");
    Item {
        key: ItemKey { vault: text(v, "vault_id"), id: text(v, "id") },
        vault_name: text(v, "vault"),
        title: text(v, "title"),
        kind: text(v, "kind"),
        subtitle: if username.is_empty() { text(v, "detail") } else { username },
        site: v["urls"][0].as_str().unwrap_or_default().to_owned(),
        favorite: v["favorite"].as_bool().unwrap_or(false),
        has_totp: v["has_totp"].as_bool().unwrap_or(false),
    }
}

impl Store {
    /// O cofre está à vista?
    pub fn open(&self) -> bool {
        self.link == Link::Up && self.status.as_ref().is_some_and(|s| !s.locked)
    }

    fn ask(&self, tag: Tag, method: &'static str, params: Value) -> Call {
        Call { tag, method, params, epoch: self.epoch }
    }

    fn ask_status(&self) -> Call {
        self.ask(Tag::Status, "status", Value::Null)
    }

    fn ask_contents(&self) -> Vec<Call> {
        let mut calls = vec![self.ask(Tag::Vaults, "vaults", json!({})), self.ask(Tag::Items, "list", json!({}))];
        calls.extend(self.selected.as_ref().map(|key| self.ask_detail(key)));
        calls
    }

    fn ask_detail(&self, key: &ItemKey) -> Call {
        self.ask(Tag::Detail(key.clone()), "get", json!({ "vault": key.vault, "item": key.id }))
    }

    /// Nada do cofre fica depois de travar ou de perder o daemon, nem a edição.
    fn forget(&mut self) {
        self.epoch += 1;
        self.vaults.clear();
        self.items.clear();
        self.selected = None;
        self.detail = None;
        self.edit = None;
    }

    pub fn on_event(&mut self, event: Event) -> Vec<Call> {
        let (method, params) = match event {
            Event::Connected => {
                self.link = Link::Up;
                return vec![self.ask_status()];
            }
            Event::Disconnected => {
                self.link = Link::Down;
                self.status = None;
                self.forget();
                return Vec::new();
            }
            Event::Notification { method, params } => (method, params),
        };
        match method.as_str() {
            "locked" => {
                if let Some(status) = &mut self.status {
                    status.locked = true;
                }
                self.forget();
                vec![self.ask_status()]
            }
            // Uma conta saiu, e o que era dela também.
            "account_locked" => {
                self.forget();
                vec![self.ask_status()]
            }
            "unlocked" | "settings_changed" => vec![self.ask_status()],
            "vaults_changed" if self.open() => self.ask_contents(),
            "synced" => {
                self.sync = sync_state(&params);
                if self.open() { self.ask_contents() } else { Vec::new() }
            }
            _ => Vec::new(),
        }
    }

    pub fn on_reply(&mut self, ticket: Ticket, reply: Reply) -> Vec<Call> {
        let mut reply = reply.map(Secret);
        if ticket.epoch != self.epoch {
            return Vec::new(); // descartada e apagada da memória
        }
        match (ticket.tag, &mut reply) {
            (Tag::Status, Ok(s)) => return self.on_status(&s.0),
            (Tag::Vaults, Ok(v)) => {
                self.vaults =
                    v.0.as_array()
                        .into_iter()
                        .flatten()
                        .map(|v| Vault {
                            id: text(v, "vault_id"),
                            name: text(v, "name"),
                            writable: v["permission"] != "read",
                            shared: v["shared"].as_bool().unwrap_or(false),
                        })
                        .collect();
            }
            (Tag::Items, Ok(v)) => {
                self.items = v.0.as_array().into_iter().flatten().map(parse_item).collect();
            }
            (Tag::Detail(key), reply) if self.selected.as_ref() == Some(&key) => match reply {
                Ok(v) => self.detail = Some(std::mem::take(v)),
                Err(e) if e.code == codes::NOT_FOUND => {
                    self.selected = None;
                    self.detail = None;
                }
                Err(_) => {}
            },
            (Tag::EditSource(key), Ok(v)) if self.selected.as_ref() == Some(&key) && self.edit.is_none() => {
                let original = Secret(v.0["item"].take());
                self.edit = Some(Edit { key, original, changed: Secret(json!({})) });
            }
            _ => {}
        }
        Vec::new()
    }

    fn on_status(&mut self, s: &Value) -> Vec<Call> {
        let was_open = self.open();
        self.status = Some(Status {
            locked: s["locked"].as_bool().unwrap_or(true),
            accounts: s["accounts"].as_i64().unwrap_or(0),
            quick_unlock: s["quick_unlock"].as_bool().unwrap_or(false),
            security_key: s["security_key"]["enrolled"].as_bool().unwrap_or(false),
            owns_background: s["background_app"].as_str().map(|app| app == "next"),
        });
        match (was_open, self.open()) {
            (true, false) => {
                self.forget();
                Vec::new()
            }
            (_, true) if !was_open || self.items.is_empty() => self.ask_contents(),
            _ => Vec::new(),
        }
    }

    /// Mostra um item, com os segredos ocultos.
    pub fn select(&mut self, key: ItemKey) -> Vec<Call> {
        self.edit = None;
        self.detail = None;
        let call = self.ask_detail(&key);
        self.selected = Some(key);
        vec![call]
    }

    /// Pede o item com os segredos: sem eles, salvar gravaria os pontinhos.
    pub fn start_edit(&mut self) -> Vec<Call> {
        let Some(key) = self.selected.clone().filter(|_| self.edit.is_none()) else { return Vec::new() };
        let params = json!({ "vault": key.vault, "item": key.id, "reveal": true });
        vec![self.ask(Tag::EditSource(key), "get", params)]
    }

    /// Registra um campo mudado na edição, pelo caminho dele (`/data/password`).
    pub fn change(&mut self, field: &str, mut value: Value) {
        let Some(edit) = &mut self.edit else { return wipe(&mut value) };
        let Some(changed) = edit.changed.0.as_object_mut() else { return };
        if edit.original.0.pointer(field) == Some(&value) {
            // Voltou ao que era.
            if let Some(mut old) = changed.remove(field) {
                wipe(&mut old);
            }
            wipe(&mut value);
        } else if let Some(mut old) = changed.insert(field.to_owned(), value) {
            wipe(&mut old);
        }
    }

    pub fn has_changes(&self) -> bool {
        self.edit.as_ref().is_some_and(|e| e.changed.0.as_object().is_some_and(|c| !c.is_empty()))
    }
}

/// O pior estado entre as contas.
fn sync_state(accounts: &Value) -> SyncState {
    let failed = accounts.as_array().into_iter().flatten().filter(|a| a.get("error").is_some());
    failed.fold(SyncState::Idle, |state, a| {
        if state == SyncState::Error || a["offline"] != true { SyncState::Error } else { SyncState::Offline }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_worst_account_decides_the_sync_state() {
        assert_eq!(sync_state(&json!([{ "pulled": 0 }])), SyncState::Idle);
        assert_eq!(sync_state(&json!([{ "error": "x", "offline": true }, {}])), SyncState::Offline);
        let mixed = json!([{ "error": "x", "offline": false }, { "error": "x", "offline": true }]);
        assert_eq!(sync_state(&mixed), SyncState::Error);
    }
}
