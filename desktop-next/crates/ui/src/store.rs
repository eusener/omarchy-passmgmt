//! O estado do app, sem janelas nem rede: recebe avisos e respostas do daemon e
//! devolve as chamadas a fazer. As janelas só desenham o que está aqui.

mod edit;
mod settings;
mod watch;

use std::collections::{BTreeSet, VecDeque};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use omapasswd_proto::ipc::{RpcError, codes};
use serde_json::{Value, json};

pub use edit::{Edit, Problem};
pub use watch::{Group, Watchtower};

use crate::fields;
use crate::icons::fold;
use crate::ipc::{DISCONNECTED, Event, Reply};
use crate::secret::Secret;

/// Um sync mais velho que isto não garante que o servidor ainda responde.
const FRESH_SYNC: Duration = Duration::from_secs(5 * 60);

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

/// O que a janela mostra ao lado da barra lateral.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Page {
    #[default]
    Items,
    Watchtower,
    Settings,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum Filter {
    #[default]
    All,
    Favorites,
    Vault(String),
    Kind(&'static str),
}

impl Filter {
    fn admits(&self, item: &Item) -> bool {
        match self {
            Self::All => true,
            Self::Favorites => item.favorite,
            Self::Vault(id) => &item.key.vault == id,
            Self::Kind(kind) => item.kind == *kind,
        }
    }
}

/// O que sai de uma edição, e por isso pode precisar de confirmação.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Intent {
    Select(ItemKey),
    /// Abre o item já em edição.
    Edit(ItemKey),
    New(&'static str),
    /// Cancela a edição.
    Close,
    Quit,
}

/// Um aviso passageiro.
#[derive(Debug, Clone, PartialEq)]
pub enum Notice {
    /// O rótulo do campo e em quantos segundos a cópia é apagada.
    Copied(String, i64),
    /// O item não tem o campo (título, rótulo).
    NothingToCopy(String, String),
    CopyFailed,
    Trashed(String),
    Ignored,
    Checked,
    CheckIncomplete,
    NoVault,
    Failed(RpcError),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Undo {
    Trash(ItemKey),
    Ignore(ItemKey),
}

#[derive(Debug, Clone, PartialEq)]
pub struct Toast {
    /// Cada aviso tem o seu, para o prazo de um não fechar o seguinte.
    pub id: u64,
    pub notice: Notice,
    pub undo: Option<Undo>,
}

/// O código 2FA do item à vista.
#[derive(Debug)]
pub struct Totp {
    pub code: Secret,
    pub period: i64,
    /// Segundos desde a época Unix.
    pub expires_at: i64,
}

impl Totp {
    pub fn remaining(&self, now: i64) -> i64 {
        (self.expires_at - now).clamp(0, self.period)
    }
}

/// Segundos desde a época Unix.
pub fn unix_now() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SyncState {
    #[default]
    Idle,
    Syncing,
    Offline,
    Error,
}

/// A que pergunta uma resposta pertence.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Tag {
    Status,
    Accounts,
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
    /// Um campo do item à vista: o título dele e o rótulo do campo.
    CopyValue(String, String),
    /// O item com os segredos, para mostrar este campo.
    Reveal(ItemKey, String),
    Totp(ItemKey),
    /// O item como está agora, antes de gravar a edição.
    SaveCheck(ItemKey),
    Save,
    FavoriteSource(ItemKey),
    Favorite(ItemKey),
    /// Com o título, para o aviso.
    Trash(ItemKey, String),
    Restore(ItemKey),
    Watchtower,
    Check,
    Ignore(ItemKey, bool),
    Generate,
    Settings,
    SettingSource,
    SettingSaved,
    Sync,
    Lock,
    ShowUnlock,
}

impl Tag {
    /// O que veio do cofre não vale depois de travar; o resto, sim.
    fn is_vault_data(&self) -> bool {
        use Tag::*;
        !matches!(
            self,
            Status
                | Accounts
                | Unlock(_)
                | Prompt
                | Answer
                | Copy(..)
                | Settings
                | SettingSource
                | SettingSaved
                | Sync
                | Lock
                | ShowUnlock
        )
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
    /// E-mail e servidor de cada conta deste dispositivo.
    pub accounts: Vec<(String, String)>,
    pub vaults: Vec<Vault>,
    /// Todos os itens; no acesso rápido, só os da busca.
    pub items: Vec<Item>,
    /// Já se sabe o que há no cofre: antes disso, uma lista vazia não diz nada.
    pub loaded: bool,
    /// O resultado da última busca, na janela.
    found: Vec<Item>,
    /// O que a lista da janela mostra: a busca dentro do filtro.
    pub listed: Vec<Item>,
    /// A lista mudou de assunto: a posição volta ao começo.
    from_the_top: bool,
    pub page: Page,
    pub filter: Filter,
    pub selected: Option<ItemKey>,
    pub detail: Option<Secret>,
    /// O item com os segredos, só enquanto algum está à vista.
    revealed: Option<Secret>,
    /// Os caminhos dos segredos à vista.
    visible: BTreeSet<String>,
    pub totp: Option<Totp>,
    asking_totp: bool,
    pub edit: Option<Edit>,
    /// Quantas edições já começaram: cada uma tem o próprio formulário.
    pub edits: u32,
    /// O que espera a confirmação de descartar a edição.
    pub pending: Option<Intent>,
    /// A saída foi pedida e confirmada.
    pub quitting: bool,
    pub toast: Option<Toast>,
    toasts: u64,
    pub watchtower: Option<Watchtower>,
    pub checking: bool,
    /// A última senha do gerador, enquanto ele está aberto.
    pub generated: Option<Secret>,
    pub settings: Option<Value>,
    setting_changes: VecDeque<(&'static str, Value)>,
    /// Quantas vezes o segundo plano foi devolvido ao app atual por este.
    pub handed_over: u32,
    /// Quantas vezes o desbloqueio pedido na bandeja precisou da janela.
    pub window_requests: u32,
    showing_unlock: bool,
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
    /// A posição escolhida na lista.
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

pub(crate) fn parse_item(v: &Value) -> Item {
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
        let mut calls = vec![
            self.ask(Tag::Vaults, "vaults", json!({})),
            self.ask(Tag::Items, "list", json!({})),
            self.ask_watchtower(),
        ];
        if !self.query.is_empty() {
            calls.push(self.ask_search());
        }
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
        self.loaded = false;
        self.found.clear();
        self.listed.clear();
        self.clear_detail();
        self.edit = None;
        self.pending = None;
        self.toast = None;
        self.watchtower = None;
        self.checking = false;
        self.generated = None;
        self.cursor = 0;
        self.copy_failure = None;
        if self.scope == Scope::Window {
            self.query.clear();
        }
    }

    fn clear_detail(&mut self) {
        self.selected = None;
        self.detail = None;
        self.totp = None;
        self.asking_totp = false;
        self.hide_secrets();
    }

    fn hide_secrets(&mut self) {
        self.revealed = None;
        self.visible.clear();
    }

    fn say(&mut self, notice: Notice, undo: Option<Undo>) {
        self.toasts += 1;
        self.toast = Some(Toast { id: self.toasts, notice, undo });
    }

    /// Recalcula a lista da janela, com a escolha no mesmo item.
    fn refresh(&mut self) {
        let at = self.listed.get(self.cursor).map(|i| i.key.clone());
        let source = if self.query.is_empty() { &self.items } else { &self.found };
        self.listed = source.iter().filter(|i| self.filter.admits(i)).cloned().collect();
        let at = at.filter(|_| !std::mem::take(&mut self.from_the_top));
        self.cursor = at.and_then(|key| self.listed.iter().position(|i| i.key == key)).unwrap_or(0);
    }

    pub fn on_event(&mut self, event: Event) -> Vec<Call> {
        let (method, params) = match event {
            Event::Connected => {
                self.link = Link::Up;
                return match self.scope {
                    Scope::Prompt(_) => self.ask_prompt(),
                    Scope::Quick => vec![self.ask_status()],
                    Scope::Window => {
                        vec![self.ask_status(), self.ask_settings(), self.ask(Tag::Accounts, "accounts", Value::Null)]
                    }
                };
            }
            Event::Disconnected => {
                self.link = Link::Down;
                self.status = None;
                self.sync = SyncState::Idle;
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
            "settings_changed" if self.scope == Scope::Window => vec![self.ask_status(), self.ask_settings()],
            "unlocked" | "settings_changed" => vec![self.ask_status()],
            "watchtower_changed" if self.open() && self.scope == Scope::Window => vec![self.ask_watchtower()],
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
            (Tag::Accounts, Ok(v)) => {
                let accounts = v.0.as_array().into_iter().flatten();
                self.accounts = accounts.map(|a| (text(a, "email"), text(a, "server_url"))).collect();
            }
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
                // O serviço os manda pelo identificador, que é aleatório. Os só seus
                // vêm antes: um item novo não pode cair num compartilhado por acaso.
                self.vaults.sort_by_cached_key(|v| (v.shared, v.name.to_lowercase()));
                if let Filter::Vault(id) = &self.filter
                    && self.vaults.iter().all(|v| &v.id != id)
                {
                    self.filter = Filter::All;
                    self.refresh();
                }
            }
            (Tag::Items, Ok(v)) => {
                self.loaded = true;
                self.items = v.0.as_array().into_iter().flatten().map(parse_item).collect();
                self.items.sort_by_cached_key(|i| fold(&i.title));
                self.refresh();
            }
            (Tag::Detail(key), reply) if self.selected.as_ref() == Some(&key) => match reply {
                Ok(v) => return self.on_detail(key, std::mem::take(v)),
                Err(e) if e.code == codes::NOT_FOUND => self.clear_detail(),
                Err(_) => {}
            },
            (Tag::EditSource(key), reply) => self.on_edit_source(key, reply),
            (Tag::SaveCheck(key), reply) => return self.on_save_check(key, reply),
            (Tag::Save, reply) => return self.on_saved(reply),
            (Tag::FavoriteSource(key), reply) => return self.on_favorite_source(key, reply),
            (Tag::Trash(key, title), reply) => self.on_trashed(key, title, reply),
            (Tag::Restore(key), Ok(_)) => return self.request(Intent::Select(key)),
            (Tag::Reveal(key, path), Ok(v)) if self.selected.as_ref() == Some(&key) => {
                self.revealed = Some(Secret(v.0["item"].take()));
                self.visible.insert(path);
            }
            (Tag::Totp(key), reply) if self.selected.as_ref() == Some(&key) => {
                self.asking_totp = false;
                self.totp = reply.as_mut().ok().map(|v| Totp {
                    code: Secret(v.0["code"].take()),
                    period: v.0["period"].as_i64().unwrap_or(30),
                    expires_at: unix_now() + v.0["remaining"].as_i64().unwrap_or(0),
                });
            }
            (Tag::Watchtower, Ok(v)) => self.watchtower = Some(Watchtower::parse(&v.0)),
            (Tag::Check, reply) => self.on_checked(reply),
            (Tag::Ignore(key, ignored), reply) => return self.on_ignored(key, ignored, reply),
            (Tag::Generate, Ok(v)) => self.generated = Some(std::mem::take(v)),
            (Tag::Settings, Ok(v)) => self.settings = Some(v.0.take()),
            (Tag::SettingSource, reply) => return self.on_setting_source(reply),
            (Tag::SettingSaved, reply) => return self.on_setting_saved(reply),
            (Tag::Sync, reply) => {
                self.sync = reply.as_ref().map_or(SyncState::Error, |v| sync_state(&v.0));
            }
            (Tag::ShowUnlock, reply) => {
                if std::mem::take(&mut self.showing_unlock) && reply.is_err() {
                    self.window_requests += 1;
                }
            }
            (Tag::CopyValue(_, label), Ok(v)) => {
                self.say(Notice::Copied(label, v.0["clear_after_secs"].as_i64().unwrap_or(0)), None);
            }
            (Tag::CopyValue(title, label), Err(e)) => {
                let missing = e.code == codes::NOT_FOUND;
                self.say(if missing { Notice::NothingToCopy(title, label) } else { Notice::CopyFailed }, None);
            }
            (Tag::Search(query), Ok(v)) if query == self.query && self.scope == Scope::Window => {
                self.found = v.0.as_array().into_iter().flatten().map(parse_item).collect();
                self.refresh();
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
            (Tag::Favorite(_) | Tag::Restore(_) | Tag::Reveal(..) | Tag::Lock, Err(e)) => {
                self.say(Notice::Failed(e.clone()), None);
            }
            _ => {}
        }
        Vec::new()
    }

    fn on_detail(&mut self, key: ItemKey, detail: Secret) -> Vec<Call> {
        let has_totp = !detail.0.pointer("/item/data/totp").unwrap_or(&Value::Null).is_null();
        if self.detail.as_ref().map(|d| &d.0["item"]) != Some(&detail.0["item"]) {
            // Os segredos à vista podem não ser mais os do item.
            self.hide_secrets();
            self.totp = None;
        }
        self.detail = Some(detail);
        if has_totp && self.totp.is_none() && !self.asking_totp { vec![self.ask_totp(key)] } else { Vec::new() }
    }

    fn ask_totp(&mut self, key: ItemKey) -> Call {
        self.asking_totp = true;
        let params = json!({ "vault": key.vault, "item": key.id });
        self.ask(Tag::Totp(key), "totp", params)
    }

    /// Passou um segundo: um código vencido é trocado.
    pub fn tick(&mut self, now: i64) -> Vec<Call> {
        let expired = self.totp.as_ref().is_some_and(|t| now >= t.expires_at);
        match self.selected.clone() {
            Some(key) if expired && !self.asking_totp => vec![self.ask_totp(key)],
            _ => Vec::new(),
        }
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
            (_, true) if !was_open || self.items.is_empty() => {
                let mut calls = self.ask_contents();
                let age = unix_now() - s["last_sync_at"].as_i64().unwrap_or(0) / 1000;
                if !was_open && self.scope == Scope::Window && age > FRESH_SYNC.as_secs() as i64 {
                    calls.extend(self.sync_now());
                }
                calls
            }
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
        self.from_the_top = true;
        if self.scope == Scope::Window && query.is_empty() {
            self.refresh();
            return Vec::new();
        }
        if self.open() { vec![self.ask_search()] } else { Vec::new() }
    }

    /// Move a escolha na lista, sem dar a volta.
    pub fn step(&mut self, by: isize) {
        self.copy_failure = None;
        let count = if self.scope == Scope::Window { self.listed.len() } else { self.items.len() };
        self.cursor = self.cursor.saturating_add_signed(by).min(count.saturating_sub(1));
    }

    /// Copia um campo do item escolhido. O segredo não passa por este processo.
    pub fn copy(&mut self, field: CopyField) -> Vec<Call> {
        self.copy_failure = None;
        let Some(item) = self.items.get(self.cursor) else { return Vec::new() };
        let params = json!({ "vault_id": item.key.vault, "item_id": item.key.id, "field": field.name() });
        vec![self.ask(Tag::Copy(item.title.clone(), field), "copy", params)]
    }

    /// Copia um campo do item à vista.
    pub fn copy_value(&mut self, field: &str, label: String) -> Vec<Call> {
        let Some(key) = self.selected.clone() else { return Vec::new() };
        let title =
            self.detail.as_ref().map(|d| fields::text(&d.0["item"], fields::TITLE).to_owned()).unwrap_or_default();
        let params = json!({ "vault_id": key.vault, "item_id": key.id, "field": field });
        vec![self.ask(Tag::CopyValue(title, label), "copy", params)]
    }

    pub fn show_filter(&mut self, filter: Filter) {
        self.page = Page::Items;
        if self.filter != filter {
            self.filter = filter;
            self.from_the_top = true;
            self.refresh();
        }
    }

    pub fn count(&self, filter: &Filter) -> usize {
        self.items.iter().filter(|i| filter.admits(i)).count()
    }

    pub fn can_write(&self, vault: &str) -> bool {
        self.vaults.iter().any(|v| v.id == vault && v.writable)
    }

    pub fn vault_name(&self, id: &str) -> &str {
        self.vaults.iter().find(|v| v.id == id).map_or("", |v| &v.name)
    }

    /// Mostra um item, com os segredos ocultos.
    fn select(&mut self, key: ItemKey) -> Vec<Call> {
        self.clear_detail();
        if let Some(at) = self.listed.iter().position(|i| i.key == key) {
            self.cursor = at;
        }
        let call = self.ask_detail(&key);
        self.selected = Some(key);
        vec![call]
    }

    /// Mostra ou oculta um segredo do item à vista.
    pub fn toggle_secret(&mut self, path: &str) -> Vec<Call> {
        if self.visible.remove(path) {
            if self.visible.is_empty() {
                self.revealed = None;
            }
            return Vec::new();
        }
        if self.revealed.is_some() {
            self.visible.insert(path.to_owned());
            return Vec::new();
        }
        let Some(key) = self.selected.clone() else { return Vec::new() };
        let params = json!({ "vault": key.vault, "item": key.id, "reveal": true });
        vec![self.ask(Tag::Reveal(key, path.to_owned()), "get", params)]
    }

    /// O segredo em `path`, se está à vista.
    pub fn secret(&self, path: &str) -> Option<&Value> {
        self.revealed.as_ref().filter(|_| self.visible.contains(path)).and_then(|item| item.0.pointer(path))
    }

    pub fn undo(&mut self) -> Vec<Call> {
        match self.toast.take().and_then(|t| t.undo) {
            Some(Undo::Trash(key)) => {
                let params = json!({ "vault": key.vault, "item": key.id });
                vec![self.ask(Tag::Restore(key), "trash.restore", params)]
            }
            Some(Undo::Ignore(key)) => self.ignore(key, false),
            None => Vec::new(),
        }
    }

    pub fn dismiss_toast(&mut self, id: u64) {
        if self.toast.as_ref().is_some_and(|t| t.id == id) {
            self.toast = None;
        }
    }

    pub fn generate(&mut self, options: Value) -> Vec<Call> {
        vec![self.ask(Tag::Generate, "generate", options)]
    }

    pub fn sync_now(&mut self) -> Vec<Call> {
        self.sync = SyncState::Syncing;
        vec![self.ask(Tag::Sync, "sync", Value::Null)]
    }

    pub fn lock(&mut self) -> Vec<Call> {
        vec![self.ask(Tag::Lock, "lock", Value::Null)]
    }

    /// Pede ao daemon o painel de desbloqueio. Sem ninguém para abri-lo, ou sem
    /// conta para destravar, a janela é que mostra o que fazer.
    pub fn show_unlock(&mut self) -> Vec<Call> {
        if self.link != Link::Up || self.no_account() {
            self.window_requests += 1;
            return Vec::new();
        }
        self.showing_unlock = true;
        vec![self.ask(Tag::ShowUnlock, "unlock.show", Value::Null)]
    }

    /// O daemon não confirmou o painel a tempo.
    pub fn unlock_not_shown(&mut self) {
        if std::mem::take(&mut self.showing_unlock) {
            self.window_requests += 1;
        }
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
