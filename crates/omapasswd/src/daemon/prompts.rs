//! Pedidos de interação do daemon para o usuário (aprovar terminal, aprovar
//! assinatura SSH, confirmar passkey, destravar a pedido do CLI).
//!
//! Se há uma GUI conectada, ela recebe o evento `prompt` e responde com
//! `prompt.answer`. Se não há, o daemon inicia `omapasswd-gui --prompt <id>`
//! com `systemd-run --user --collect`: a janela vira uma unit própria, fora do
//! cgroup do daemon, então reiniciar o daemon não a fecha, e ela recebe o
//! ambiente gráfico da sessão do usuário.
//!
//! O pedido de destravar é diferente: ele sempre abre o painel, mesmo com uma
//! GUI conectada (o app na bandeja tem a janela escondida), e há um só por
//! vez. Quem pede enquanto ele está aberto espera pela mesma resposta.

use std::collections::HashMap;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use serde_json::{Value, json};
use tokio::sync::{broadcast, oneshot};

use super::session::Event;

/// Tempo máximo esperando a resposta do usuário.
pub const PROMPT_TIMEOUT: Duration = Duration::from_secs(90);

/// Tempo que o painel de destravar tem para se conectar antes de um novo pedido
/// iniciá-lo de novo.
pub const RELAUNCH_AFTER: Duration = Duration::from_secs(15);

/// Um pedido pendente.
#[derive(Debug, Clone, PartialEq)]
pub struct Prompt {
    pub id: String,
    pub kind: String,
    pub details: Value,
}

/// O pedido de destravar pendente, com todos os que esperam por ele.
struct Unlock {
    prompt: Prompt,
    waiters: Vec<oneshot::Sender<Value>>,
    /// A conexão do painel: a primeira que buscou o pedido com `prompt.get`.
    panel: Option<u64>,
    launched: Instant,
}

#[derive(Default)]
struct Inner {
    pending: HashMap<String, (Prompt, Option<oneshot::Sender<Value>>)>,
    unlock: Option<Unlock>,
}

/// Distribui pedidos e recolhe respostas.
#[derive(Clone)]
pub struct Prompts {
    inner: Arc<Mutex<Inner>>,
    events: broadcast::Sender<Event>,
    /// Prazo do pedido de destravar, contado do primeiro que pediu.
    pub unlock_timeout: Duration,
    pub relaunch_after: Duration,
    /// Substitui o comando que abre o painel (testes); o id vai no fim.
    pub command: Option<Vec<String>>,
    /// Conexões de GUI abertas agora.
    pub gui_connections: Arc<AtomicUsize>,
}

#[derive(Debug, Clone, PartialEq, thiserror::Error)]
pub enum PromptError {
    #[error("o usuário não respondeu a tempo")]
    Timeout,
    #[error("não foi possível abrir a janela de confirmação: {0}")]
    Launch(String),
}

/// O comando que abre a janela do pedido. `OMAPASSWD_PROMPT_CMD` substitui o
/// padrão (testes, instalações sem systemd).
pub fn launch_command(id: &str) -> Vec<String> {
    if let Ok(custom) = std::env::var("OMAPASSWD_PROMPT_CMD") {
        let mut v: Vec<String> = custom.split_whitespace().map(str::to_owned).collect();
        v.push(id.to_owned());
        return v;
    }
    ["systemd-run", "--user", "--collect", "--quiet", "omapasswd-gui", "--prompt", id].map(str::to_owned).to_vec()
}

impl Prompts {
    pub fn new(events: broadcast::Sender<Event>) -> Self {
        Self {
            inner: Arc::default(),
            events,
            unlock_timeout: PROMPT_TIMEOUT,
            relaunch_after: RELAUNCH_AFTER,
            command: None,
            gui_connections: Arc::default(),
        }
    }

    /// A trava nunca fica presa num `await`.
    fn inner(&self) -> MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn launch(&self, id: &str) -> Result<(), PromptError> {
        let cmd = match &self.command {
            Some(c) => c.iter().cloned().chain([id.to_owned()]).collect(),
            None => launch_command(id),
        };
        tokio::process::Command::new(&cmd[0])
            .args(&cmd[1..])
            .spawn()
            .map(|_| ())
            .map_err(|e| PromptError::Launch(e.to_string()))
    }

    fn emit(&self, method: &str, id: &str) {
        let _ = self.events.send(Event { method: method.into(), params: json!({ "id": id }) });
    }

    /// Abre o painel de destravar, ou junta-se ao que já está aberto. O valor
    /// devolvido recebe a resposta; quem não precisa dela pode descartá-lo.
    pub fn request_unlock(&self, requested_by: &str) -> Result<oneshot::Receiver<Value>, PromptError> {
        let (tx, rx) = oneshot::channel();
        let mut inner = self.inner();
        if let Some(u) = &mut inner.unlock {
            if u.panel.is_some() {
                self.emit("prompt_focus", &u.prompt.id);
            } else if u.launched.elapsed() >= self.relaunch_after {
                u.launched = Instant::now();
                self.launch(&u.prompt.id)?;
            }
            u.waiters.push(tx);
            return Ok(rx);
        }
        let id = omapasswd_core::crypto::account::new_id().map_err(|e| PromptError::Launch(e.to_string()))?;
        self.launch(&id)?;
        let details = json!({ "requested_by": requested_by });
        inner.unlock = Some(Unlock {
            prompt: Prompt { id: id.clone(), kind: "unlock".into(), details },
            waiters: vec![tx],
            panel: None,
            launched: Instant::now(),
        });
        drop(inner);
        // Um prazo só, do primeiro pedido: renovar deixaria um programa em laço
        // manter o painel na tela.
        let prompts = self.clone();
        tokio::spawn(async move {
            tokio::time::sleep(prompts.unlock_timeout).await;
            prompts.close_unlock(|u| u.prompt.id == id, None);
        });
        Ok(rx)
    }

    /// Encerra o pedido de destravar, se `matches`, entrega a resposta a todos e
    /// avisa o painel. Sem resposta (`None`), quem espera recebe o prazo esgotado.
    fn close_unlock(&self, matches: impl FnOnce(&Unlock) -> bool, answer: Option<Value>) -> bool {
        let Some(u) = self.inner().unlock.take_if(|u| matches(u)) else { return false };
        if let Some(answer) = answer {
            for tx in u.waiters {
                let _ = tx.send(answer.clone());
            }
        }
        self.emit("prompt_closed", &u.prompt.id);
        true
    }

    /// O cofre destravou, por qualquer meio: atende quem esperava por isso.
    pub fn unlocked(&self) {
        self.close_unlock(|_| true, Some(json!({ "approved": true })));
    }

    /// Liga o pedido de destravar à conexão que o buscou. `false` se outra já o
    /// tem: um painel repetido se fecha sozinho. Outros pedidos passam direto.
    pub fn claim(&self, id: &str, connection: u64) -> bool {
        match &mut self.inner().unlock {
            Some(u) if u.prompt.id == id => *u.panel.get_or_insert(connection) == connection,
            _ => true,
        }
    }

    /// A conexão fechou: se era a do painel, ninguém mais vai responder.
    pub fn disconnected(&self, connection: u64) {
        self.close_unlock(|u| u.panel == Some(connection), Some(deny()));
    }

    /// Pede ao usuário e espera a resposta. `notify` avisa as GUIs conectadas.
    pub async fn ask(&self, kind: &str, details: Value, notify: impl FnOnce(&Prompt)) -> Result<Value, PromptError> {
        let id = omapasswd_core::crypto::account::new_id().map_err(|e| PromptError::Launch(e.to_string()))?;
        let prompt = Prompt { id: id.clone(), kind: kind.to_owned(), details };
        let (tx, rx) = oneshot::channel();
        self.inner().pending.insert(id.clone(), (prompt.clone(), Some(tx)));
        if self.gui_connections.load(Ordering::SeqCst) > 0 {
            notify(&prompt);
        } else {
            if let Err(e) = self.launch(&id) {
                self.inner().pending.remove(&id);
                return Err(e);
            }
        }
        let result = tokio::time::timeout(PROMPT_TIMEOUT, rx).await;
        self.inner().pending.remove(&id);
        match result {
            Ok(Ok(answer)) => Ok(answer),
            _ => Err(PromptError::Timeout),
        }
    }

    /// Detalhes de um pedido pendente (a janela aberta por `--prompt` busca aqui).
    pub fn get(&self, id: &str) -> Option<Prompt> {
        let inner = self.inner();
        let unlock = inner.unlock.as_ref().map(|u| &u.prompt).filter(|p| p.id == id);
        unlock.or_else(|| inner.pending.get(id).map(|(p, _)| p)).cloned()
    }

    /// Pedidos pendentes (uma GUI que abriu depois do aviso). O de
    /// destravar fica de fora: ele é só do painel.
    pub fn pending(&self) -> Vec<Prompt> {
        self.inner().pending.values().map(|(p, _)| p.clone()).collect()
    }

    /// Entrega a resposta. Devolve `false` se o pedido não existe mais.
    pub fn answer(&self, id: &str, answer: Value) -> bool {
        if self.close_unlock(|u| u.prompt.id == id, Some(answer.clone())) {
            return true;
        }
        let mut inner = self.inner();
        match inner.pending.get_mut(id).and_then(|(_, tx)| tx.take()) {
            Some(tx) => tx.send(answer).is_ok(),
            None => false,
        }
    }
}

/// Resposta "aprovado" / "negado" padronizada.
pub fn approved(answer: &Value) -> bool {
    answer.get("approved").and_then(Value::as_bool).unwrap_or(false)
}

pub fn deny() -> Value {
    json!({ "approved": false })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn launches_outside_the_daemon_cgroup() {
        // SAFETY: nenhum outro teste deste módulo lê a variável.
        unsafe { std::env::remove_var("OMAPASSWD_PROMPT_CMD") };
        let cmd = launch_command("abc");
        assert_eq!(&cmd[..3], ["systemd-run", "--user", "--collect"]);
        assert_eq!(&cmd[cmd.len() - 2..], ["--prompt", "abc"]);
    }
}
