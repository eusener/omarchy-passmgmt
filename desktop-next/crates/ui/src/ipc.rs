//! Cliente do daemon para uma janela: várias chamadas ao mesmo tempo, avisos no
//! meio delas e reconexão. JSON-RPC, uma mensagem por linha.

use std::collections::HashMap;
use std::io::{BufRead, BufReader, Write};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

use futures_channel::oneshot;
use omapasswd_next_platform::{Connection, Transport};
use omapasswd_proto::ipc::{Request, RpcError};
use serde_json::{Value, json};
use zeroize::Zeroizing;

use crate::secret::wipe;

/// O daemon não está ao alcance. Código só deste app.
pub const DISCONNECTED: i64 = -1;

const RETRY: Duration = Duration::from_millis(500);

pub type Reply = Result<Value, RpcError>;

#[derive(Debug, Clone, PartialEq)]
pub enum Event {
    Connected,
    Disconnected,
    Notification { method: String, params: Value },
}

struct Live {
    writer: Box<dyn Write + Send>,
    close: Box<dyn Fn() + Send + Sync>,
    pending: HashMap<u64, oneshot::Sender<Reply>>,
}

#[derive(Default)]
struct Shared {
    live: Mutex<Option<Live>>,
    next_id: AtomicU64,
    stopped: AtomicBool,
}

impl Shared {
    fn live(&self) -> MutexGuard<'_, Option<Live>> {
        self.live.lock().unwrap_or_else(|e| e.into_inner())
    }
}

/// Descartar o cliente encerra a conexão.
pub struct Client {
    shared: Arc<Shared>,
}

fn disconnected() -> RpcError {
    RpcError { code: DISCONNECTED, message: "o serviço local não está respondendo".into() }
}

impl Client {
    pub fn start(transport: Arc<dyn Transport>) -> (Self, async_channel::Receiver<Event>) {
        let shared = Arc::new(Shared { next_id: AtomicU64::new(1), ..Default::default() });
        let (tx, rx) = async_channel::unbounded();
        let run = shared.clone();
        std::thread::spawn(move || {
            while !run.stopped.load(Ordering::SeqCst) {
                if let Ok(connection) = transport.connect() {
                    // O erro é o fim da conexão, avisado abaixo.
                    let connected = serve(&run, connection, &tx).unwrap_or(false);
                    // Descartar os envios pendentes responde a quem espera.
                    drop(run.live().take());
                    if connected && tx.send_blocking(Event::Disconnected).is_err() {
                        return;
                    }
                }
                std::thread::sleep(RETRY);
            }
        });
        (Self { shared }, rx)
    }

    pub fn call(&self, method: &str, params: Value) -> impl Future<Output = Reply> + Send + 'static {
        let (tx, rx) = oneshot::channel();
        let id = self.shared.next_id.fetch_add(1, Ordering::SeqCst);
        if let Some(live) = &mut *self.shared.live() {
            live.pending.insert(id, tx);
            let mut request = Request::new(id, method, params);
            let sent = send(&mut live.writer, &request);
            wipe(&mut request.params);
            if sent.is_err() {
                live.pending.remove(&id);
                (live.close)();
            }
        }
        async move { rx.await.unwrap_or_else(|_| Err(disconnected())) }
    }
}

/// Devolve o segundo plano ao app atual, sem janela: serve para quando este não
/// consegue desenhar.
pub fn use_current_app(transport: &dyn Transport) -> Result<(), String> {
    let Connection { reader, mut writer, close } = transport.connect().map_err(|e| e.to_string())?;
    let mut reader = BufReader::new(reader);
    let mut ask = |id: u64, method: &str, params: Value| -> Result<Value, String> {
        send(&mut writer, &Request::new(id, method, params)).map_err(|e| e.to_string())?;
        loop {
            let mut line = String::new();
            if reader.read_line(&mut line).map_err(|e| e.to_string())? == 0 {
                return Err(disconnected().message);
            }
            let Some(mut message) = parse(&line).filter(|m| m["id"] == id) else { continue };
            return match message["error"]["message"].as_str() {
                Some(reason) => Err(reason.to_owned()),
                None => Ok(message["result"].take()),
            };
        }
    };
    let done = ask(0, "hello", json!({ "role": "gui", "client": "omapasswd-next" }))
        .and_then(|_| ask(1, "settings", Value::Null))
        .and_then(|mut settings| {
            settings["background_app"] = json!("current");
            ask(2, "settings.set", settings)
        });
    close();
    done.map(drop)
}

impl Drop for Client {
    fn drop(&mut self) {
        self.shared.stopped.store(true, Ordering::SeqCst);
        if let Some(live) = &*self.shared.live() {
            (live.close)();
        }
    }
}

fn send(writer: &mut Box<dyn Write + Send>, request: &Request) -> std::io::Result<()> {
    // Pode levar uma senha: some da memória depois do envio.
    let mut line = Zeroizing::new(serde_json::to_vec(request)?);
    line.push(b'\n');
    writer.write_all(&line)?;
    writer.flush()
}

/// Atende uma conexão até ela cair. `true` se chegou a valer.
fn serve(shared: &Shared, connection: Connection, events: &async_channel::Sender<Event>) -> std::io::Result<bool> {
    let Connection { reader, mut writer, close } = connection;
    let mut reader = BufReader::new(reader);
    send(&mut writer, &Request::new(0, "hello", json!({ "role": "gui", "client": "omapasswd-next" })))?;
    let mut line = Zeroizing::new(String::new());
    if reader.read_line(&mut line)? == 0 || parse(&line).is_none_or(|v| v.get("result").is_none()) {
        return Ok(false);
    }
    *shared.live() = Some(Live { writer, close, pending: HashMap::new() });
    if shared.stopped.load(Ordering::SeqCst) || events.send_blocking(Event::Connected).is_err() {
        return Ok(false);
    }
    loop {
        // Uma linha nova por mensagem: reaproveitar a anterior deixaria segredos
        // no buffer entre uma e outra.
        let mut line = Zeroizing::new(String::new());
        match reader.read_line(&mut line) {
            Ok(0) | Err(_) => return Ok(true),
            Ok(_) => {}
        }
        let Some(mut message) = parse(&line) else { continue };
        if let Some(id) = message["id"].as_u64() {
            let waiting = shared.live().as_mut().and_then(|l| l.pending.remove(&id));
            if let Some(tx) = waiting {
                let reply = match serde_json::from_value::<RpcError>(message["error"].take()) {
                    Ok(e) => Err(e),
                    Err(_) => Ok(message["result"].take()),
                };
                let _ = tx.send(reply);
            }
        } else if let Some(method) = message["method"].as_str() {
            let event = Event::Notification { method: method.into(), params: message["params"].take() };
            if events.send_blocking(event).is_err() {
                return Ok(true);
            }
        }
    }
}

fn parse(line: &str) -> Option<Value> {
    serde_json::from_str::<Value>(line).ok().filter(Value::is_object)
}
