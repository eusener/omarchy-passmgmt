//! `omapasswd native-host`: o processo que o navegador executa pelo native
//! messaging. Ele lê mensagens da extensão na entrada padrão (tamanho de 4
//! bytes em ordem nativa + JSON), repassa cada uma ao daemon numa conexão de
//! papel `native-host` e devolve a resposta com o mesmo `id`.
//!
//! Cada pedido usa a própria conexão: um `unlock.prompt` esperando o usuário
//! não segura as sugestões das outras abas. Sem daemon, cada pedido volta com
//! um erro que o popup sabe explicar.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use omapasswd_proto::ipc::{Hello, Role, codes};
use serde_json::{Value, json};
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};
use tokio::sync::Mutex;

use crate::client::{Client, ClientError};

/// O Chromium recusa mensagens do host maiores que 1 MiB; as da extensão
/// para o host podem ter até 4 GiB, mas nada aqui passa de alguns KiB.
const MAX_MESSAGE: usize = 1024 * 1024;

async fn read_message<R: AsyncRead + Unpin>(input: &mut R) -> std::io::Result<Option<Value>> {
    let mut len = [0u8; 4];
    match input.read_exact(&mut len).await {
        Ok(_) => {}
        Err(e) if e.kind() == std::io::ErrorKind::UnexpectedEof => return Ok(None),
        Err(e) => return Err(e),
    }
    let len = u32::from_ne_bytes(len) as usize;
    if len > MAX_MESSAGE {
        return Err(std::io::Error::new(std::io::ErrorKind::InvalidData, "mensagem grande demais"));
    }
    let mut buf = vec![0u8; len];
    input.read_exact(&mut buf).await?;
    serde_json::from_slice(&buf).map(Some).map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))
}

async fn write_message<W: AsyncWrite + Unpin>(output: &Mutex<W>, value: &Value) -> std::io::Result<()> {
    let bytes = serde_json::to_vec(value).expect("serializa");
    let mut out = output.lock().await;
    out.write_all(&(bytes.len() as u32).to_ne_bytes()).await?;
    out.write_all(&bytes).await?;
    out.flush().await
}

/// O `hello` do native host, com a origem da extensão quando o navegador a deu.
fn hello(origin: &Option<String>) -> Hello {
    Hello { role: Role::NativeHost, client: "native-host".into(), origin: origin.clone() }
}

/// A origem que o navegador passa ao host: o Chromium dá `chrome-extension://<id>/`;
/// o Firefox dá o caminho do manifest e depois o ID da extensão.
pub fn origin_from_args(args: &[String]) -> Option<String> {
    args.iter()
        .find(|a| a.starts_with("chrome-extension://"))
        .or_else(|| args.iter().rev().find(|a| a.contains('@') && !a.contains('/')))
        .cloned()
}

async fn answer(socket: &Path, origin: &Option<String>, id: Value, method: &str, params: Value) -> Value {
    let result = match Client::connect_hello(socket, hello(origin)).await {
        Ok(mut c) => c.call(method, params).await,
        Err(e) => Err(e),
    };
    match result {
        Ok(v) => json!({ "id": id, "result": v }),
        Err(ClientError::Rpc(e)) => json!({ "id": id, "error": { "code": e.code, "message": e.message } }),
        Err(ClientError::Io(_)) => json!({ "id": id, "error": {
            "code": codes::UNAVAILABLE,
            "message": "o omapasswd não está rodando: abra o app ou rode systemctl --user start omapasswd.socket",
        }}),
        Err(e) => json!({ "id": id, "error": { "code": codes::INTERNAL, "message": e.to_string() } }),
    }
}

/// Presença: enquanto o navegador mantém este processo (a porta da extensão
/// aberta), uma conexão ociosa com o daemon diz que a extensão está
/// conectada. Os pedidos usam conexões próprias e curtas, que sozinhas só
/// contariam durante um pedido. Se o daemon reiniciar, reconecta.
async fn presence(socket: Arc<PathBuf>, origin: Arc<Option<String>>) {
    loop {
        if let Ok(mut c) = Client::connect_hello(&socket, hello(&origin)).await {
            c.closed().await;
        }
        tokio::time::sleep(std::time::Duration::from_secs(2)).await;
    }
}

/// Repassa mensagens até a entrada fechar (o navegador fecha a porta).
pub async fn relay<R, W>(mut input: R, output: W, socket: PathBuf, origin: Option<String>) -> std::io::Result<()>
where
    R: AsyncRead + Unpin,
    W: AsyncWrite + Unpin + Send + 'static,
{
    let output = Arc::new(Mutex::new(output));
    let socket = Arc::new(socket);
    let origin = Arc::new(origin);
    let mut tasks = tokio::task::JoinSet::new();
    let present = tokio::spawn(presence(socket.clone(), origin.clone()));
    let _stop = AbortOnDrop(present);
    while let Some(msg) = read_message(&mut input).await? {
        let id = msg.get("id").cloned().unwrap_or(Value::Null);
        let Some(method) = msg.get("method").and_then(Value::as_str).map(str::to_owned) else {
            let e = json!({ "id": id, "error": { "code": codes::INVALID_REQUEST, "message": "mensagem sem método" } });
            write_message(&output, &e).await?;
            continue;
        };
        let params = msg.get("params").cloned().unwrap_or(Value::Null);
        let (output, socket, origin) = (output.clone(), socket.clone(), origin.clone());
        tasks.spawn(async move {
            let reply = answer(&socket, &origin, id, &method, params).await;
            let _ = write_message(&output, &reply).await;
        });
    }
    while tasks.join_next().await.is_some() {}
    Ok(())
}

struct AbortOnDrop(tokio::task::JoinHandle<()>);

impl Drop for AbortOnDrop {
    fn drop(&mut self) {
        self.0.abort();
    }
}

pub async fn run(args: &[String]) -> std::process::ExitCode {
    match relay(tokio::io::stdin(), tokio::io::stdout(), crate::paths::daemon_socket(), origin_from_args(args)).await {
        Ok(()) => std::process::ExitCode::SUCCESS,
        Err(e) => {
            tracing::error!(%e, "native messaging");
            std::process::ExitCode::FAILURE
        }
    }
}
