//! O estado do app, sem janelas nem rede: recebe avisos e respostas do daemon e
//! devolve as chamadas a fazer. As janelas só desenham o que está aqui.

use omapasswd_proto::ipc::{RpcError, codes};
use serde_json::{Value, json};

use crate::ipc::{DISCONNECTED, Event, Reply};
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
    /// Ligado nas opções, mesmo que ainda falte a primeira senha mestra.
    pub quick_unlock_enabled: bool,
    pub fingerprint: bool,
    /// `None` sem chave cadastrada neste dispositivo.
    pub security_key: Option<SecurityKey>,
    /// O segundo plano é deste app. `None`: o omapasswd instalado é antigo demais
    /// para ter a escolha, e é preciso atualizá-lo.
    pub owns_background: Option<bool>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SecurityKey {
    /// Faz 14 dias que a senha mestra não é usada: desta vez, só com ela.
    pub password_required: bool,
    /// A biblioteca que fala com a chave está instalada.
    pub library: bool,
    pub connected: bool,
}

/// O que este processo mostra. Decide o que buscar no daemon.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum Scope {
    #[default]
    Window,
    Quick,
    /// O painel do pedido com este id.
    Prompt(String),
}

/// Um pedido de outro programa ao usuário.
#[derive(Debug, Clone, PartialEq)]
pub struct Prompt {
    pub kind: String,
    pub details: Value,
}

/// Como destravar. Os textos são apagados da memória depois do envio.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Method {
    Password,
    Quick,
    Key,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CopyField {
    Password,
    Username,
    Totp,
}

impl CopyField {
    fn name(self) -> &'static str {
        match self {
            Self::Password => "password",
            Self::Username => "username",
            Self::Totp => "totp",
        }
    }
}

/// Uma cópia que não aconteceu.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CopyFailure {
    pub title: String,
    pub field: CopyField,
    /// O item não tem o campo; senão, foi o serviço que falhou.
    pub missing: bool,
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
    /// A busca por este texto.
    Search(String),
    Unlock(Method),
    Prompt,
    Answer,
    Copy(String, CopyField),
}

impl Tag {
    /// O que veio do cofre não vale depois de travar; o resto, sim.
    fn is_vault_data(&self) -> bool {
        matches!(self, Tag::Vaults | Tag::Items | Tag::Detail(_) | Tag::EditSource(_) | Tag::Search(_))
    }
}

#[derive(Debug)]
pub struct Call {
    pub tag: Tag,
    pub method: &'static str,
    pub params: Secret,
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
    pub scope: Scope,
    /// O pedido deste painel, depois de o daemon o entregar.
    pub prompt: Option<Prompt>,
    /// Este painel não tem mais o que mostrar.
    pub finished: bool,
    /// Quantas vezes o daemon pediu para o painel voltar a ter o teclado.
    pub focus_requests: u32,
    /// Um desbloqueio está em andamento.
    pub unlocking: Option<Method>,
    pub unlock_error: Option<(Method, RpcError)>,
    /// O texto buscado; `items` traz o resultado dele.
    pub query: String,
    /// A posição escolhida em `items`.
    pub cursor: usize,
    pub copy_failure: Option<CopyFailure>,
    /// A janela já desenhou: só então o pedido pode ser buscado.
    drawn: bool,
    close_when_idle: bool,
    answering: bool,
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
    pub fn new(scope: Scope) -> Self {
        Self { scope, ..Self::default() }
    }

    /// O cofre está à vista?
    pub fn open(&self) -> bool {
        self.link == Link::Up && self.status.as_ref().is_some_and(|s| !s.locked)
    }

    fn ask(&self, tag: Tag, method: &'static str, params: Value) -> Call {
        Call { tag, method, params: Secret(params), epoch: self.epoch }
    }

    fn ask_status(&self) -> Call {
        self.ask(Tag::Status, "status", Value::Null)
    }

    fn ask_contents(&self) -> Vec<Call> {
        match self.scope {
            Scope::Window => {}
            Scope::Quick => return vec![self.ask_search()],
            Scope::Prompt(_) => return Vec::new(),
        }
        let mut calls = vec![self.ask(Tag::Vaults, "vaults", json!({})), self.ask(Tag::Items, "list", json!({}))];
        calls.extend(self.selected.as_ref().map(|key| self.ask_detail(key)));
        calls
    }

    fn ask_detail(&self, key: &ItemKey) -> Call {
        self.ask(Tag::Detail(key.clone()), "get", json!({ "vault": key.vault, "item": key.id }))
    }

    fn ask_search(&self) -> Call {
        self.ask(Tag::Search(self.query.clone()), "search", json!({ "query": self.query }))
    }

    /// O pedido vem antes do estado, que espera uma sincronização em andamento.
    fn ask_prompt(&self) -> Vec<Call> {
        match &self.scope {
            Scope::Prompt(id) if self.drawn => {
                vec![self.ask(Tag::Prompt, "prompt.get", json!({ "id": id })), self.ask_status()]
            }
            _ => Vec::new(),
        }
    }

    /// Nada do cofre fica depois de travar ou de perder o daemon, nem a edição.
    fn forget(&mut self) {
        self.epoch += 1;
        self.vaults.clear();
        self.items.clear();
        self.selected = None;
        self.detail = None;
        self.edit = None;
        self.cursor = 0;
        self.copy_failure = None;
    }

    pub fn on_event(&mut self, event: Event) -> Vec<Call> {
        let (method, params) = match event {
            Event::Connected => {
                self.link = Link::Up;
                return match self.scope {
                    Scope::Prompt(_) => self.ask_prompt(),
                    _ => vec![self.ask_status()],
                };
            }
            Event::Disconnected => {
                self.link = Link::Down;
                self.status = None;
                self.forget();
                // O daemon já recusou o pedido de um painel que perdeu a conexão.
                self.finished |= self.prompt.is_some();
                return Vec::new();
            }
            Event::Notification { method, params } => (method, params),
        };
        match method.as_str() {
            "prompt_closed" | "prompt_focus" => {
                if !matches!(&self.scope, Scope::Prompt(id) if params["id"] == **id) {
                } else if method == "prompt_focus" {
                    self.focus_requests += 1;
                } else if self.unlocking.is_some() {
                    // Um desbloqueio em andamento termina antes.
                    self.close_when_idle = true;
                } else {
                    self.finished = true;
                }
                Vec::new()
            }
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
        if ticket.epoch != self.epoch && ticket.tag.is_vault_data() {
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
            (Tag::Search(query), Ok(v)) if query == self.query => {
                self.items = v.0.as_array().into_iter().flatten().map(parse_item).collect();
                self.cursor = self.cursor.min(self.items.len().saturating_sub(1));
            }
            (Tag::Prompt, Ok(v)) => {
                self.prompt = Some(Prompt { kind: text(&v.0, "kind"), details: v.0["details"].take() });
            }
            // Já respondido, vencido ou de outro painel. Sem conexão, tenta de novo.
            (Tag::Prompt, Err(e)) => self.finished |= e.code != DISCONNECTED,
            (Tag::Answer, _) => self.answering = false,
            (Tag::Unlock(method), reply) => {
                self.unlocking = None;
                self.unlock_error = reply.as_ref().err().map(|e| (method, e.clone()));
                if matches!(self.scope, Scope::Prompt(_)) && (reply.is_ok() || self.close_when_idle) {
                    self.finished = true;
                } else {
                    // Uma falha pode ter tirado um dos métodos.
                    return vec![self.ask_status()];
                }
            }
            (Tag::Copy(..), Ok(_)) => self.finished |= self.scope == Scope::Quick,
            (Tag::Copy(title, field), Err(e)) => {
                self.copy_failure = Some(CopyFailure { title, field, missing: e.code == codes::NOT_FOUND });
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
            quick_unlock_enabled: s["quick_unlock_enabled"].as_bool().unwrap_or(false),
            fingerprint: s["fingerprint"].as_bool().unwrap_or(false),
            security_key: (s["security_key"]["enrolled"] == true).then(|| SecurityKey {
                password_required: s["security_key"]["password_required"] == true,
                library: s["security_key"]["library"] != false,
                connected: s["security_key"]["connected"] != false,
            }),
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

    /// A janela desenhou o primeiro quadro: agora, sim, o pedido é deste painel.
    /// Antes disso, uma falha gráfica deixaria o pedido com quem não o mostra.
    pub fn drawn(&mut self) -> Vec<Call> {
        if std::mem::replace(&mut self.drawn, true) || self.link != Link::Up {
            return Vec::new();
        }
        self.ask_prompt()
    }

    /// Falta entrar numa conta neste dispositivo.
    pub fn no_account(&self) -> bool {
        self.status.as_ref().is_some_and(|s| s.accounts == 0)
    }

    /// Há resposta a caminho do daemon: ainda não é hora de encerrar o processo.
    pub fn answering(&self) -> bool {
        self.answering
    }

    /// Responde ao pedido e encerra o painel. Só a primeira resposta vale.
    pub fn answer(&mut self, approved: bool, remember: bool) -> Vec<Call> {
        let Scope::Prompt(id) = &self.scope else { return Vec::new() };
        if self.finished || self.prompt.is_none() {
            return Vec::new();
        }
        let answer =
            if remember { json!({ "approved": approved, "remember": true }) } else { json!({ "approved": approved }) };
        let params = json!({ "id": id, "answer": answer });
        self.finished = true;
        self.answering = true;
        vec![self.ask(Tag::Answer, "prompt.answer", params)]
    }

    /// `secret` é a senha mestra ou o PIN da chave.
    pub fn unlock(&mut self, method: Method, secret: String) -> Vec<Call> {
        let secret = Secret(secret.into());
        if self.unlocking.is_some() {
            return Vec::new();
        }
        self.unlocking = Some(method);
        self.unlock_error = None;
        let (name, params) = match method {
            Method::Password => ("unlock", json!({ "password": secret.0 })),
            Method::Key => ("unlock.fido2", json!({ "pin": secret.0 })),
            Method::Quick => ("unlock.quick", Value::Null),
        };
        vec![self.ask(Tag::Unlock(method), name, params)]
    }

    pub fn search(&mut self, query: &str) -> Vec<Call> {
        self.copy_failure = None;
        if self.query == query {
            return Vec::new();
        }
        self.query = query.to_owned();
        self.cursor = 0;
        if self.open() { vec![self.ask_search()] } else { Vec::new() }
    }

    /// Move a escolha na lista, sem dar a volta.
    pub fn step(&mut self, by: isize) {
        self.copy_failure = None;
        self.cursor = self.cursor.saturating_add_signed(by).min(self.items.len().saturating_sub(1));
    }

    /// Copia um campo do item escolhido. O segredo não passa por este processo.
    pub fn copy(&mut self, field: CopyField) -> Vec<Call> {
        self.copy_failure = None;
        let Some(item) = self.items.get(self.cursor) else { return Vec::new() };
        let params = json!({ "vault_id": item.key.vault, "item_id": item.key.id, "field": field.name() });
        vec![self.ask(Tag::Copy(item.title.clone(), field), "copy", params)]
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
