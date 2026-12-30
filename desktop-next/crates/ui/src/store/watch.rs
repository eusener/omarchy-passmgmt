//! A Watchtower: os grupos de alertas, a checagem e o "Ignorar".

use omapasswd_proto::ipc::RpcError;
use serde_json::{Value, json};

use super::{Call, Item, ItemKey, Notice, Store, Tag, Undo, parse_item};
use crate::secret::Secret;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Group {
    Breached,
    Reused,
    Weak,
    No2fa,
}

impl Group {
    pub const ALL: [Group; 4] = [Group::Breached, Group::Reused, Group::Weak, Group::No2fa];
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Watchtower {
    /// A busca por senhas vazadas está ligada.
    pub enabled: bool,
    groups: [Vec<Item>; 4],
}

impl Watchtower {
    pub(super) fn parse(v: &Value) -> Self {
        let items = |list: &Value| list.as_array().into_iter().flatten().map(parse_item).collect::<Vec<_>>();
        let reused = v["reused"].as_array().into_iter().flatten().flat_map(|g| items(&g["items"])).collect();
        Self {
            enabled: v["breach_check"].as_bool().unwrap_or(true),
            groups: [items(&v["breached"]), reused, items(&v["weak"]), items(&v["no_2fa"])],
        }
    }

    pub fn group(&self, group: Group) -> &[Item] {
        &self.groups[group as usize]
    }

    pub fn has(&self, group: Group, key: &ItemKey) -> bool {
        self.group(group).iter().any(|i| &i.key == key)
    }

    pub fn is_clear(&self) -> bool {
        self.groups.iter().all(Vec::is_empty)
    }
}

impl Store {
    pub(super) fn ask_watchtower(&self) -> Call {
        self.ask(Tag::Watchtower, "watchtower", Value::Null)
    }

    pub fn check(&mut self) -> Vec<Call> {
        if std::mem::replace(&mut self.checking, true) {
            return Vec::new();
        }
        vec![self.ask(Tag::Check, "watchtower.check", json!({ "force": true }))]
    }

    pub(super) fn on_checked(&mut self, reply: &Result<Secret, RpcError>) {
        self.checking = false;
        match reply {
            Ok(v) => {
                self.watchtower = Some(Watchtower::parse(&v.0));
                let notice = if v.0["error"].is_null() { Notice::Checked } else { Notice::CheckIncomplete };
                self.say(notice, None);
            }
            Err(e) => self.say(Notice::Failed(e.clone()), None),
        }
    }

    pub fn ignore(&mut self, key: ItemKey, ignored: bool) -> Vec<Call> {
        let params = json!({ "vault": key.vault, "item": key.id, "ignored": ignored });
        vec![self.ask(Tag::Ignore(key, ignored), "watchtower.ignore", params)]
    }

    pub(super) fn on_ignored(&mut self, key: ItemKey, ignored: bool, reply: &Result<Secret, RpcError>) -> Vec<Call> {
        match reply {
            Ok(_) if ignored => self.say(Notice::Ignored, Some(Undo::Ignore(key))),
            Ok(_) => {}
            Err(e) => {
                self.say(Notice::Failed(e.clone()), None);
                return Vec::new();
            }
        }
        vec![self.ask_watchtower()]
    }
}
