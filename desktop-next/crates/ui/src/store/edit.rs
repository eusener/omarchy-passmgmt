//! Criar, editar, favoritar e apagar sem perder nada do item (D10).

use omapasswd_proto::ipc::{RpcError, codes};
use serde_json::{Value, json};

use super::{Call, Intent, ItemKey, Notice, Page, Store, Tag, Undo};
use crate::fields;
use crate::secret::{Secret, wipe};

/// Por que a edição ainda não foi gravada.
#[derive(Debug)]
pub enum Problem {
    NoTitle,
    Refused(RpcError),
    /// O item mudou em outro lugar; esta é a versão nova.
    Changed(Secret),
    /// O item foi apagado em outro lugar.
    Gone,
}

/// Uma edição em andamento: o item como estava e só os campos que mudaram.
#[derive(Debug)]
pub struct Edit {
    /// `None` num item novo.
    pub key: Option<ItemKey>,
    pub vault: String,
    pub original: Secret,
    pub changed: Secret,
    pub saving: bool,
    pub problem: Option<Problem>,
}

impl Edit {
    pub fn kind(&self) -> &str {
        fields::text(&self.original.0, "/data/type")
    }

    /// O valor de um campo como está na tela.
    pub fn value(&self, path: &str) -> &str {
        self.changed.0.get(path).and_then(Value::as_str).unwrap_or_else(|| fields::text(&self.original.0, path))
    }

    fn has_changes(&self) -> bool {
        self.changed.0.as_object().is_some_and(|c| !c.is_empty())
    }

    /// Os campos mudados sobre `base`; o resto dela fica como está.
    fn applied_to(&self, base: &Value) -> Secret {
        let mut item = Secret(base.clone());
        for (path, value) in self.changed.0.as_object().into_iter().flatten() {
            put(&mut item.0, path, value.clone());
        }
        item
    }
}

fn put(item: &mut Value, path: &str, mut value: Value) {
    let empty = value.as_str() == Some("");
    if path == fields::SITE {
        let urls = &mut item["data"]["urls"];
        if !urls.is_array() {
            *urls = json!([]);
        }
        let urls = urls.as_array_mut().expect("lista criada acima");
        match (urls.is_empty(), empty) {
            (true, true) => {}
            (true, false) => urls.push(json!({ "url": value })),
            (false, true) => wipe(&mut urls.remove(0)),
            (false, false) => urls[0]["url"] = value,
        }
        return;
    }
    if path == fields::TOTP && empty {
        value = Value::Null;
    }
    if let Some(slot) = item.pointer_mut(path) {
        wipe(slot);
        *slot = value;
    } else if let Some((parent, name)) = path.rsplit_once('/')
        && let Some(parent) = item.pointer_mut(parent).and_then(Value::as_object_mut)
    {
        parent.insert(name.to_owned(), value);
    }
}

/// Mudou alguma coisa que importa? Usar um item também mexe nele.
fn same(a: &Value, b: &Value) -> bool {
    const VOLATILE: [&str; 4] = ["updated_at", "conflict_resolved", "use_count", "last_used_at"];
    let (Some(a), Some(b)) = (a.as_object(), b.as_object()) else { return a == b };
    let differs = |x: &serde_json::Map<String, Value>, y: &serde_json::Map<String, Value>| {
        x.iter().any(|(k, v)| !VOLATILE.contains(&k.as_str()) && y.get(k) != Some(v))
    };
    !differs(a, b) && !differs(b, a)
}

impl Store {
    /// Pede o item com os segredos: sem eles, salvar gravaria os pontinhos.
    pub fn start_edit(&mut self) -> Vec<Call> {
        let Some(key) = self.selected.clone().filter(|_| self.edit.is_none()) else { return Vec::new() };
        if !self.can_write(&key.vault) {
            return Vec::new();
        }
        vec![self.ask_source(Tag::EditSource(key.clone()), &key)]
    }

    fn ask_source(&self, tag: Tag, key: &ItemKey) -> Call {
        self.ask(tag, "get", json!({ "vault": key.vault, "item": key.id, "reveal": true }))
    }

    pub(super) fn on_edit_source(&mut self, key: ItemKey, reply: &mut Result<Secret, RpcError>) {
        if self.selected.as_ref() != Some(&key) || self.edit.is_some() {
            return;
        }
        match reply {
            Ok(v) => {
                let original = Secret(v.0["item"].take());
                self.page = Page::Items;
                self.edit = Some(Edit {
                    vault: key.vault.clone(),
                    key: Some(key),
                    original,
                    changed: Secret(json!({})),
                    saving: false,
                    problem: None,
                });
                self.edits += 1;
            }
            Err(e) => self.say(Notice::Failed(e.clone()), None),
        }
    }

    /// O cofre de um item novo: o filtrado ou, sem ele, o primeiro com escrita, e um
    /// compartilhado só se não houver outro.
    fn vault_for_new(&self) -> Option<String> {
        let filtered = match &self.filter {
            super::Filter::Vault(id) if self.can_write(id) => Some(id.clone()),
            _ => None,
        };
        filtered.or_else(|| self.vaults.iter().find(|v| v.writable).map(|v| v.id.clone()))
    }

    pub(super) fn start_new(&mut self, kind: &str) -> Vec<Call> {
        let Some(vault) = self.vault_for_new() else {
            self.say(Notice::NoVault, None);
            return Vec::new();
        };
        let mut data = json!({ "type": kind });
        match kind {
            "login" => data["urls"] = json!([]),
            "wifi_network" => {
                data["ssid"] = json!("");
                data["security"] = json!("wpa_psk");
            }
            _ => {}
        }
        self.page = Page::Items;
        self.edit = Some(Edit {
            key: None,
            vault,
            // O daemon preenche a versão, o id e as datas.
            original: Secret(json!({
                "schema": 1, "id": "", "created_at": 0, "updated_at": 0,
                "title": "", "notes": "", "data": data,
            })),
            changed: Secret(json!({})),
            saving: false,
            problem: None,
        });
        self.edits += 1;
        Vec::new()
    }

    /// Registra um campo mudado na edição, pelo caminho dele (`/data/password`).
    pub fn change(&mut self, field: &str, mut value: Value) {
        let Some(edit) = &mut self.edit else { return wipe(&mut value) };
        let Some(changed) = edit.changed.0.as_object_mut() else { return };
        let before = edit.original.0.pointer(field).filter(|v| !v.is_null());
        if before == Some(&value) || (before.is_none() && value == "") {
            // Voltou ao que era.
            if let Some(mut old) = changed.remove(field) {
                wipe(&mut old);
            }
            wipe(&mut value);
        } else if let Some(mut old) = changed.insert(field.to_owned(), value) {
            wipe(&mut old);
        }
        if matches!(edit.problem, Some(Problem::NoTitle | Problem::Refused(_))) {
            edit.problem = None;
        }
    }

    pub fn has_changes(&self) -> bool {
        self.edit.as_ref().is_some_and(Edit::has_changes)
    }

    pub fn save(&mut self) -> Vec<Call> {
        let Some(edit) = self.edit.as_mut().filter(|e| !e.saving) else { return Vec::new() };
        if edit.value(fields::TITLE).trim().is_empty() {
            edit.problem = Some(Problem::NoTitle);
            return Vec::new();
        }
        let Some(key) = edit.key.clone() else {
            let item = edit.applied_to(&edit.original.0);
            return self.send_item(item);
        };
        if !edit.has_changes() {
            self.edit = None;
            return Vec::new();
        }
        edit.saving = true;
        edit.problem = None;
        vec![self.ask_source(Tag::SaveCheck(key.clone()), &key)]
    }

    fn send_item(&mut self, mut item: Secret) -> Vec<Call> {
        let Some(edit) = &mut self.edit else { return Vec::new() };
        edit.saving = true;
        edit.problem = None;
        let params = json!({ "vault": edit.vault, "item": item.0.take() });
        vec![self.ask(Tag::Save, "item.save", params)]
    }

    /// O item como está agora: igual ao do começo da edição, ou não.
    pub(super) fn on_save_check(&mut self, key: ItemKey, reply: &mut Result<Secret, RpcError>) -> Vec<Call> {
        let Some(edit) = self.edit.as_mut().filter(|e| e.saving && e.key.as_ref() == Some(&key)) else {
            return Vec::new();
        };
        match reply {
            Ok(v) => {
                let now = Secret(v.0["item"].take());
                if same(&now.0, &edit.original.0) {
                    let item = edit.applied_to(&now.0);
                    return self.send_item(item);
                }
                edit.problem = Some(Problem::Changed(now));
            }
            Err(e) if e.code == codes::NOT_FOUND => edit.problem = Some(Problem::Gone),
            Err(e) => edit.problem = Some(Problem::Refused(e.clone())),
        }
        edit.saving = false;
        Vec::new()
    }

    pub(super) fn on_saved(&mut self, reply: &Result<Secret, RpcError>) -> Vec<Call> {
        let Some(edit) = self.edit.as_mut().filter(|e| e.saving) else { return Vec::new() };
        match reply {
            Ok(v) => {
                self.edit = None;
                let key = ItemKey { vault: super::text(&v.0, "vault_id"), id: super::text(&v.0, "id") };
                match self.pending.take() {
                    Some(intent) => self.perform(intent),
                    None => self.select(key),
                }
            }
            Err(e) => {
                edit.saving = false;
                edit.problem = Some(Problem::Refused(e.clone()));
                self.pending = None;
                Vec::new()
            }
        }
    }

    /// Grava só os campos mudados, sobre a versão que veio de outro lugar.
    pub fn keep_mine(&mut self) -> Vec<Call> {
        let Some(edit) = &mut self.edit else { return Vec::new() };
        match edit.problem.take() {
            Some(Problem::Changed(now)) => edit.original = now,
            other => {
                edit.problem = other;
                return Vec::new();
            }
        }
        // Confere outra vez: ele pode ter mudado de novo enquanto o aviso esperava.
        self.save()
    }

    /// O item foi apagado: grava a edição como um item novo, sem os anexos, que
    /// foram junto com o outro.
    pub fn save_as_new(&mut self) -> Vec<Call> {
        let Some(edit) = self.edit.as_mut().filter(|e| matches!(e.problem, Some(Problem::Gone))) else {
            return Vec::new();
        };
        let mut item = edit.applied_to(&edit.original.0);
        for (name, value) in [("id", json!("")), ("created_at", json!(0)), ("attachments", json!([]))] {
            item.0[name] = value;
        }
        edit.key = None;
        edit.original = item;
        edit.changed = Secret(json!({}));
        let item = Secret(edit.original.0.clone());
        self.send_item(item)
    }

    /// Deixa a edição e mostra o item como está no cofre.
    pub fn drop_edit(&mut self) -> Vec<Call> {
        self.edit = None;
        self.pending = None;
        self.selected.clone().map(|key| self.select(key)).unwrap_or_default()
    }

    /// Faz `intent`, ou pergunta antes se há edição não salva.
    pub fn request(&mut self, intent: Intent) -> Vec<Call> {
        if let (Intent::Select(key), Some(edit)) = (&intent, &self.edit)
            && edit.key.as_ref() == Some(key)
        {
            return Vec::new();
        }
        if self.edit.as_ref().is_some_and(|e| e.saving || e.has_changes()) {
            self.pending = Some(intent);
            return Vec::new();
        }
        self.perform(intent)
    }

    pub fn confirm_discard(&mut self) -> Vec<Call> {
        let Some(intent) = self.pending.take() else { return Vec::new() };
        self.edit = None;
        self.perform(intent)
    }

    pub fn keep_editing(&mut self) {
        self.pending = None;
    }

    fn perform(&mut self, intent: Intent) -> Vec<Call> {
        self.edit = None;
        match intent {
            Intent::Select(key) => {
                self.page = Page::Items;
                self.select(key)
            }
            Intent::Edit(key) => {
                let mut calls = self.select(key);
                calls.extend(self.start_edit());
                calls
            }
            Intent::New(kind) => self.start_new(kind),
            Intent::Close => self.drop_edit(),
            Intent::Quit => {
                self.quitting = true;
                Vec::new()
            }
        }
    }

    /// Marca ou desmarca o item à vista como favorito.
    pub fn toggle_favorite(&mut self) -> Vec<Call> {
        let Some(key) = self.selected.clone().filter(|k| self.edit.is_none() && self.can_write(&k.vault)) else {
            return Vec::new();
        };
        vec![self.ask_source(Tag::FavoriteSource(key.clone()), &key)]
    }

    pub(super) fn on_favorite_source(&mut self, key: ItemKey, reply: &mut Result<Secret, RpcError>) -> Vec<Call> {
        match reply {
            Ok(v) => {
                let mut item = Secret(v.0["item"].take());
                item.0["favorite"] = json!(item.0["favorite"] != true);
                let params = json!({ "vault": key.vault, "item": item.0.take() });
                vec![self.ask(Tag::Favorite(key), "item.save", params)]
            }
            Err(e) => {
                self.say(Notice::Failed(e.clone()), None);
                Vec::new()
            }
        }
    }

    /// Manda o item à vista para a lixeira.
    pub fn trash(&mut self) -> Vec<Call> {
        let Some(key) = self.selected.clone().filter(|k| self.edit.is_none() && self.can_write(&k.vault)) else {
            return Vec::new();
        };
        let title = self.items.iter().find(|i| i.key == key).map(|i| i.title.clone()).unwrap_or_default();
        let params = json!({ "vault": key.vault, "item": key.id });
        vec![self.ask(Tag::Trash(key, title), "delete", params)]
    }

    pub(super) fn on_trashed(&mut self, key: ItemKey, title: String, reply: &Result<Secret, RpcError>) {
        if let Err(e) = reply {
            return self.say(Notice::Failed(e.clone()), None);
        }
        self.items.retain(|i| i.key != key);
        self.found.retain(|i| i.key != key);
        self.refresh();
        if self.selected.as_ref() == Some(&key) {
            self.clear_detail();
        }
        self.say(Notice::Trashed(title), Some(Undo::Trash(key)));
    }
}
