//! Pedidos de interação do daemon para o usuário (aprovar terminal, aprovar
//! assinatura SSH, confirmar passkey, destravar a pedido do CLI).
//!
//! Se há uma GUI conectada, ela recebe o evento `prompt` e responde com
//! `prompt.answer`. Se não há, o daemon inicia `omapasswd-gui --prompt <id>`
//! com `systemd-run --user --collect`: a janela vira uma unit própria, fora do
//! cgroup do daemon, então reiniciar o daemon não a fecha, e ela recebe o
//! ambiente gráfico da sessão do usuário.

use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use serde_json::{Value, json};
use tokio::sync::{Mutex, oneshot};

/// Tempo máximo esperando a resposta do usuário.
pub const PROMPT_TIMEOUT: Duration = Duration::from_secs(90);

/// Um pedido pendente.
#[derive(Debug, Clone, PartialEq)]
pub struct Prompt {
    pub id: String,
    pub kind: String,
    pub details: Value,
}

#[derive(Default)]
struct Inner {
    pending: HashMap<String, (Prompt, Option<oneshot::Sender<Value>>)>,
}

/// Distribui pedidos e recolhe respostas.
#[derive(Clone, Default)]
pub struct Prompts {
    inner: Arc<Mutex<Inner>>,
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
    /// Pede ao usuário e espera a resposta. `notify` avisa as GUIs conectadas.
    pub async fn ask(&self, kind: &str, details: Value, notify: impl FnOnce(&Prompt)) -> Result<Value, PromptError> {
        let id = omapasswd_core::crypto::account::new_id().map_err(|e| PromptError::Launch(e.to_string()))?;
        let prompt = Prompt { id: id.clone(), kind: kind.to_owned(), details };
        let (tx, rx) = oneshot::channel();
        self.inner.lock().await.pending.insert(id.clone(), (prompt.clone(), Some(tx)));
        if self.gui_connections.load(Ordering::SeqCst) > 0 {
            notify(&prompt);
        } else {
            let cmd = launch_command(&id);
            let spawned = tokio::process::Command::new(&cmd[0]).args(&cmd[1..]).spawn();
            if let Err(e) = spawned {
                self.inner.lock().await.pending.remove(&id);
                return Err(PromptError::Launch(e.to_string()));
            }
        }
        let result = tokio::time::timeout(PROMPT_TIMEOUT, rx).await;
        self.inner.lock().await.pending.remove(&id);
        match result {
            Ok(Ok(answer)) => Ok(answer),
            _ => Err(PromptError::Timeout),
        }
    }

    /// Detalhes de um pedido pendente (a janela aberta por `--prompt` busca aqui).
    pub async fn get(&self, id: &str) -> Option<Prompt> {
        self.inner.lock().await.pending.get(id).map(|(p, _)| p.clone())
    }

    /// Pedidos pendentes (uma GUI que abriu depois do aviso).
    pub async fn pending(&self) -> Vec<Prompt> {
        self.inner.lock().await.pending.values().map(|(p, _)| p.clone()).collect()
    }

    /// Entrega a resposta. Devolve `false` se o pedido não existe mais.
    pub async fn answer(&self, id: &str, answer: Value) -> bool {
        let mut inner = self.inner.lock().await;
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
