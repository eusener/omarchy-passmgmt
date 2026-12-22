//! Pedidos de interação do daemon para o usuário: destravar o cofre, aprovar um
//! terminal, aprovar uma assinatura SSH.
//!
//! Todo pedido abre o painel que desce da barra, mesmo com uma GUI conectada: o
//! app na bandeja tem a janela escondida. O daemon inicia
//! `omapasswd-gui --prompt <id>` com `systemd-run --user --collect`: a janela
//! vira uma unit própria, fora do cgroup do daemon, então reiniciar o daemon não
//! a fecha, e ela recebe o ambiente gráfico da sessão do usuário. O painel busca
//! o pedido com `prompt.get` e responde com `prompt.answer`.
//!
//! - **Destravar:** há um pedido só. Quem pede enquanto ele está aberto espera
//!   pela mesma resposta.
//! - **Aprovações:** formam uma fila, e só a primeira tem painel. Uma permissão
//!   que vale além de um uso atende também as iguais que esperam ([`Group`]).
//!
//! Os dois nunca se cruzam: destravar só se pede com o cofre travado, e travar
//! recusa todas as aprovações.

use std::collections::VecDeque;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use serde_json::{Value, json};
use tokio::sync::{broadcast, oneshot};

use super::session::Event;
use super::terminal::TerminalId;

/// Tempo máximo esperando a resposta do usuário.
pub const PROMPT_TIMEOUT: Duration = Duration::from_secs(90);

/// Tempo que o painel tem para se conectar antes de um novo pedido iniciá-lo de novo.
pub const RELAUNCH_AFTER: Duration = Duration::from_secs(15);

/// Aprovações pendentes, a da tela incluída. As que passam disso são recusadas:
/// um programa em laço não acumula pedidos sem fim.
pub const MAX_APPROVALS: usize = 16;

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

/// O que uma permissão além de um uso cobre. Fica no daemon: o painel não o vê.
#[derive(Debug, Clone, PartialEq)]
pub enum Group {
    /// Uma sessão de terminal: a resposta, qualquer que seja, vale para todos.
    Terminal(TerminalId),
    /// Chave, host e terminal: só "permitir até travar" vale para os outros.
    Ssh((String, String, TerminalId)),
}

impl Group {
    fn shares(&self, answer: &Value) -> bool {
        match self {
            Group::Terminal(_) => true,
            Group::Ssh(_) => approved(answer) && remember(answer),
        }
    }
}

type Reply = Result<Value, PromptError>;

/// Uma aprovação na fila. Só a primeira tem painel.
struct Approval {
    prompt: Prompt,
    reply: oneshot::Sender<Reply>,
    group: Option<Group>,
    panel: Option<u64>,
    /// Quando o painel foi iniciado; `None` enquanto espera a vez.
    launched: Option<Instant>,
}

/// Uma aprovação pedida. Descartá-la retira o pedido da tela ou da fila.
pub struct Waiting {
    prompts: Prompts,
    id: String,
    pub reply: oneshot::Receiver<Reply>,
}

impl Waiting {
    pub fn id(&self) -> &str {
        &self.id
    }
}

impl Drop for Waiting {
    fn drop(&mut self) {
        self.prompts.close_approval(|a| a.prompt.id == self.id, Err(PromptError::Gone));
    }
}

#[derive(Default)]
struct Inner {
    approvals: VecDeque<Approval>,
    unlock: Option<Unlock>,
}

/// Distribui pedidos e recolhe respostas.
#[derive(Clone)]
pub struct Prompts {
    inner: Arc<Mutex<Inner>>,
    events: broadcast::Sender<Event>,
    /// Prazo do pedido de destravar, contado do primeiro que pediu.
    pub unlock_timeout: Duration,
    /// Prazo de cada aprovação, contado da partida do painel dela.
    pub approval_timeout: Duration,
    pub relaunch_after: Duration,
    /// Substitui o comando que abre o painel (testes); o id vai no fim.
    pub command: Option<Vec<String>>,
}

#[derive(Debug, Clone, PartialEq, thiserror::Error)]
pub enum PromptError {
    #[error("o usuário não respondeu a tempo")]
    Timeout,
    #[error("não foi possível abrir a janela de confirmação: {0}")]
    Launch(String),
    #[error("há pedidos de aprovação demais esperando resposta")]
    TooMany,
    #[error("o painel fechou sem resposta")]
    Closed,
    #[error("quem pediu encerrou a conexão")]
    Gone,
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
            approval_timeout: PROMPT_TIMEOUT,
            relaunch_after: RELAUNCH_AFTER,
            command: None,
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

    /// Liga o pedido à conexão que o buscou. `false` se outra já o tem: um painel
    /// repetido se fecha sozinho. Um pedido que não está na tela passa direto, e
    /// `get` não o encontra.
    pub fn claim(&self, id: &str, connection: u64) -> bool {
        let mut inner = self.inner();
        let Inner { unlock, approvals } = &mut *inner;
        let panel = match (unlock, approvals.front_mut()) {
            (Some(u), _) if u.prompt.id == id => &mut u.panel,
            (_, Some(a)) if a.prompt.id == id => &mut a.panel,
            _ => return true,
        };
        *panel.get_or_insert(connection) == connection
    }

    /// Uma aprovação só é respondida pelo painel que a buscou: nada é aprovado
    /// sem ter ido para a tela.
    pub fn may_answer(&self, id: &str, connection: u64) -> bool {
        !self.inner().approvals.iter().any(|a| a.prompt.id == id && a.panel != Some(connection))
    }

    /// A conexão fechou: se era a do painel, ninguém mais vai responder.
    pub fn disconnected(&self, connection: u64) {
        self.close_unlock(|u| u.panel == Some(connection), Some(deny()));
        self.close_approval(|a| a.panel == Some(connection), Err(PromptError::Closed));
    }

    /// Põe uma aprovação na fila e, se ela é a primeira, abre o painel.
    pub fn request_approval(&self, kind: &str, details: Value, group: Option<Group>) -> Result<Waiting, PromptError> {
        let id = omapasswd_core::crypto::account::new_id().map_err(|e| PromptError::Launch(e.to_string()))?;
        let (tx, rx) = oneshot::channel();
        let mut inner = self.inner();
        if inner.approvals.len() >= MAX_APPROVALS {
            return Err(PromptError::TooMany);
        }
        if let Some(head) = inner.approvals.front_mut()
            && head.panel.is_none()
            && head.launched.is_some_and(|t| t.elapsed() >= self.relaunch_after)
        {
            head.launched = Some(Instant::now());
            // Uma falha aqui não encerra o da tela: ele segue até o prazo dele.
            let _ = self.launch(&head.prompt.id);
        }
        let prompt = Prompt { id: id.clone(), kind: kind.to_owned(), details };
        inner.approvals.push_back(Approval { prompt, reply: tx, group, panel: None, launched: None });
        self.show_next(&mut inner);
        Ok(Waiting { prompts: self.clone(), id, reply: rx })
    }

    /// Abre o painel da primeira aprovação, se ainda não abriu. A que não
    /// consegue abrir recebe o erro, e vem a próxima.
    fn show_next(&self, inner: &mut Inner) {
        while let Some(head) = inner.approvals.front_mut()
            && head.launched.is_none()
        {
            if let Err(e) = self.launch(&head.prompt.id) {
                if let Some(a) = inner.approvals.pop_front() {
                    let _ = a.reply.send(Err(e));
                }
                continue;
            }
            head.launched = Some(Instant::now());
            let (prompts, id) = (self.clone(), head.prompt.id.clone());
            tokio::spawn(async move {
                tokio::time::sleep(prompts.approval_timeout).await;
                prompts.close_approval(|a| a.prompt.id == id, Err(PromptError::Timeout));
            });
        }
    }

    /// Encerra a aprovação que `matches`, entrega a resposta do usuário também às
    /// iguais e abre a próxima. Um erro (prazo, painel fechado, desistência) vale
    /// só para ela. Quem retira o pedido primeiro vence: o resto não o acha.
    fn close_approval(&self, matches: impl Fn(&Approval) -> bool, reply: Reply) -> bool {
        let mut inner = self.inner();
        let Some(at) = inner.approvals.iter().position(matches) else { return false };
        let Some(closed) = inner.approvals.remove(at) else { return false };
        if closed.launched.is_some() {
            self.emit("prompt_closed", &closed.prompt.id);
        }
        if let (Some(group), Ok(answer)) = (&closed.group, &reply)
            && group.shares(answer)
        {
            let (same, rest) =
                std::mem::take(&mut inner.approvals).into_iter().partition(|a| a.group.as_ref() == Some(group));
            inner.approvals = rest;
            for a in same {
                let _ = a.reply.send(Ok(answer.clone()));
            }
        }
        let _ = closed.reply.send(reply);
        self.show_next(&mut inner);
        true
    }

    /// O cofre travou: recusa todas as aprovações.
    pub fn cancel_approvals(&self) {
        for a in std::mem::take(&mut self.inner().approvals) {
            if a.launched.is_some() {
                self.emit("prompt_closed", &a.prompt.id);
            }
            let _ = a.reply.send(Ok(deny()));
        }
    }

    /// Detalhes do pedido que está na tela (o painel busca aqui).
    pub fn get(&self, id: &str) -> Option<Prompt> {
        let inner = self.inner();
        let unlock = inner.unlock.as_ref().map(|u| &u.prompt);
        unlock.into_iter().chain(inner.approvals.front().map(|a| &a.prompt)).find(|p| p.id == id).cloned()
    }

    /// Entrega a resposta. Devolve `false` se o pedido não existe mais.
    pub fn answer(&self, id: &str, answer: Value) -> bool {
        self.close_unlock(|u| u.prompt.id == id, Some(answer.clone()))
            || self.close_approval(|a| a.prompt.id == id && a.panel.is_some(), Ok(answer))
    }
}

/// Resposta "aprovado" / "negado" padronizada.
pub fn approved(answer: &Value) -> bool {
    answer.get("approved").and_then(Value::as_bool).unwrap_or(false)
}

/// "Permitir até travar".
pub fn remember(answer: &Value) -> bool {
    answer.get("remember").and_then(Value::as_bool).unwrap_or(false)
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
