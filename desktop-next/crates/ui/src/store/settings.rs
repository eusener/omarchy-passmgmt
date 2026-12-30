//! As configurações do serviço, partilhadas com o app atual. Cada mudança lê o
//! que vale agora, troca um campo e grava, uma por vez: uma cópia velha desfaria
//! o que o outro app acabou de mudar.

use omapasswd_proto::ipc::RpcError;
use serde_json::{Value, json};

use super::{Call, Notice, Store, Tag};
use crate::secret::Secret;

impl Store {
    pub(super) fn ask_settings(&self) -> Call {
        self.ask(Tag::Settings, "settings", Value::Null)
    }

    pub fn setting(&self, name: &str) -> &Value {
        self.settings.as_ref().map_or(&Value::Null, |s| &s[name])
    }

    pub fn set(&mut self, name: &'static str, value: Value) -> Vec<Call> {
        self.setting_changes.push_back((name, value));
        if self.setting_changes.len() == 1 { vec![self.ask_change()] } else { Vec::new() }
    }

    fn ask_change(&self) -> Call {
        self.ask(Tag::SettingSource, "settings", Value::Null)
    }

    pub(super) fn on_setting_source(&mut self, reply: &mut Result<Secret, RpcError>) -> Vec<Call> {
        let Some((name, value)) = self.setting_changes.front() else { return Vec::new() };
        match reply {
            Ok(now) => {
                let mut now = now.0.take();
                now[*name] = value.clone();
                vec![self.ask(Tag::SettingSaved, "settings.set", now)]
            }
            Err(e) => {
                let e = e.clone();
                self.on_setting_saved(&mut Err(e))
            }
        }
    }

    pub(super) fn on_setting_saved(&mut self, reply: &mut Result<Secret, RpcError>) -> Vec<Call> {
        let change = self.setting_changes.pop_front();
        match reply {
            Ok(v) => {
                self.settings = Some(v.0.take());
                // Só depois de gravada: antes, o `omapasswd tray` ainda acharia este app.
                if change == Some(("background_app", json!("current"))) {
                    self.handed_over += 1;
                }
            }
            Err(e) => self.say(Notice::Failed(e.clone()), None),
        }
        if self.setting_changes.is_empty() { Vec::new() } else { vec![self.ask_change()] }
    }
}
