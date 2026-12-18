//! Cliente do daemon, usado pelo CLI, pelo host de native messaging e pelos testes.

use std::path::Path;

use omapasswd_proto::ipc::{Hello, Request, Response, Role, RpcError};
use serde_json::Value;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader, Lines};
use tokio::net::UnixStream;
use tokio::net::unix::{OwnedReadHalf, OwnedWriteHalf};

/// Uma conexão com o daemon, já identificada com um papel.
pub struct Client {
    lines: Lines<BufReader<OwnedReadHalf>>,
    write: OwnedWriteHalf,
    next_id: u64,
}

#[derive(Debug, thiserror::Error)]
pub enum ClientError {
    #[error("não foi possível falar com o daemon do omapasswd: {0}")]
    Io(#[from] std::io::Error),
    #[error("{}", .0.message)]
    Rpc(RpcError),
    #[error("resposta inválida do daemon")]
    Invalid,
}

impl Client {
    pub async fn connect(socket: &Path, role: Role, name: &str) -> Result<Self, ClientError> {
        Self::connect_hello(socket, Hello { role, client: name.into(), origin: None }).await
    }

    /// Conecta com um `hello` completo (o native host manda a origem da extensão).
    pub async fn connect_hello(socket: &Path, hello: Hello) -> Result<Self, ClientError> {
        let stream = UnixStream::connect(socket).await?;
        let (read, write) = stream.into_split();
        let mut c = Self { lines: BufReader::new(read).lines(), write, next_id: 1 };
        c.call("hello", serde_json::to_value(hello).expect("serializa")).await?;
        Ok(c)
    }

    /// Espera o daemon fechar a conexão (ou ela cair).
    pub async fn closed(&mut self) {
        while let Ok(Some(_)) = self.lines.next_line().await {}
    }

    /// Chama um método e espera a resposta (ignora notificações no caminho).
    pub async fn call(&mut self, method: &str, params: Value) -> Result<Value, ClientError> {
        let id = self.next_id;
        self.next_id += 1;
        let mut line = serde_json::to_vec(&Request::new(id, method, params)).expect("serializa");
        line.push(b'\n');
        self.write.write_all(&line).await?;
        loop {
            let line = self.lines.next_line().await?.ok_or(ClientError::Invalid)?;
            let value: Value = serde_json::from_str(&line).map_err(|_| ClientError::Invalid)?;
            if value.get("id").and_then(Value::as_u64) != Some(id) {
                continue;
            }
            let response: Response = serde_json::from_value(value).map_err(|_| ClientError::Invalid)?;
            return match (response.result, response.error) {
                (_, Some(e)) => Err(ClientError::Rpc(e)),
                (Some(v), None) => Ok(v),
                (None, None) => Ok(Value::Null),
            };
        }
    }

    /// Espera a próxima notificação (para a GUI e os testes).
    pub async fn next_notification(&mut self) -> Result<(String, Value), ClientError> {
        loop {
            let line = self.lines.next_line().await?.ok_or(ClientError::Invalid)?;
            let value: Value = serde_json::from_str(&line).map_err(|_| ClientError::Invalid)?;
            if value.get("id").is_none()
                && let Some(m) = value.get("method").and_then(Value::as_str)
            {
                return Ok((m.to_owned(), value.get("params").cloned().unwrap_or(Value::Null)));
            }
        }
    }
}
