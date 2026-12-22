//! Socket Unix do daemon: JSON-RPC 2.0, uma mensagem por linha.
//!
//! O diretório do socket tem modo 0700 e cada conexão é conferida por
//! `SO_PEERCRED`: só processos do mesmo UID entram. A primeira chamada é
//! `hello`, que fixa o papel da conexão; depois disso cada método passa pela
//! lista do papel antes de ser despachado.

use std::os::fd::{AsRawFd, RawFd};
use std::os::unix::fs::PermissionsExt;
use std::path::Path;

use omapasswd_proto::ipc::{Hello, Notification, Request, Response, Role, codes};
use serde_json::{Value, json};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::net::{UnixListener, UnixStream};

use super::roles;
use super::session::Daemon;

/// Só o próprio usuário pode falar com o daemon.
pub fn authorize_peer(peer_uid: u32, own_uid: u32) -> bool {
    peer_uid == own_uid
}

/// Cria o diretório (0700) e escuta no socket, removendo um socket velho.
pub fn bind(socket: &Path) -> std::io::Result<UnixListener> {
    let dir = socket.parent().expect("socket dentro de um diretório");
    std::fs::create_dir_all(dir)?;
    std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o700))?;
    if socket.exists() {
        // Se outro daemon responde, não roubamos o socket dele.
        if std::os::unix::net::UnixStream::connect(socket).is_ok() {
            return Err(std::io::Error::new(std::io::ErrorKind::AddrInUse, "outro daemon já está rodando"));
        }
        std::fs::remove_file(socket)?;
    }
    let listener = UnixListener::bind(socket)?;
    std::fs::set_permissions(socket, std::fs::Permissions::from_mode(0o600))?;
    Ok(listener)
}

/// Socket herdado do systemd (ativação por socket), se houver: `LISTEN_FDS=1`
/// com `LISTEN_PID` igual ao processo atual, no descritor 3.
pub fn systemd_listener() -> Option<UnixListener> {
    systemd_listener_at(0)
}

/// O socket `index` passado pelo systemd (0 = `daemon.sock`, 1 = `ssh-agent.sock`,
/// na ordem dos `ListenStream` de `omapasswd.socket`).
pub fn systemd_listener_at(index: u32) -> Option<UnixListener> {
    use std::os::fd::FromRawFd;
    let pid: u32 = std::env::var("LISTEN_PID").ok()?.parse().ok()?;
    let fds: u32 = std::env::var("LISTEN_FDS").ok()?.parse().ok()?;
    if pid != std::process::id() || fds <= index {
        return None;
    }
    // SAFETY: o systemd entregou os descritores a partir do 3 a este processo, e
    // cada um é usado uma vez só.
    let std_listener = unsafe { std::os::unix::net::UnixListener::from_raw_fd(3 + index as i32) };
    std_listener.set_nonblocking(true).ok()?;
    UnixListener::from_std(std_listener).ok()
}

/// Aceita conexões para sempre.
pub async fn serve(listener: UnixListener, daemon: Daemon) {
    let own_uid = unsafe { libc::getuid() };
    loop {
        let Ok((stream, _)) = listener.accept().await else {
            continue;
        };
        let cred = stream.peer_cred().ok();
        let peer_uid = cred.as_ref().map(|c| c.uid()).unwrap_or(u32::MAX);
        let peer_pid = cred.and_then(|c| c.pid());
        if !authorize_peer(peer_uid, own_uid) {
            tracing::warn!(peer_uid, "conexão de outro usuário recusada");
            continue;
        }
        let daemon = daemon.clone();
        tokio::spawn(async move {
            if let Err(e) = handle(stream, daemon, peer_pid).await {
                tracing::debug!(%e, "conexão encerrada");
            }
        });
    }
}

async fn write(stream: &mut tokio::net::unix::OwnedWriteHalf, value: &impl serde::Serialize) -> std::io::Result<()> {
    let mut line = serde_json::to_vec(value).expect("serializa");
    line.push(b'\n');
    stream.write_all(&line).await
}

/// Conta as conexões da extensão enquanto estiverem abertas.
struct HostGuard(std::sync::Arc<std::sync::atomic::AtomicUsize>);

impl Drop for HostGuard {
    fn drop(&mut self) {
        self.0.fetch_sub(1, std::sync::atomic::Ordering::SeqCst);
    }
}

/// Uma conexão que cai sem responder solta o pedido que buscou.
struct PanelGuard {
    prompts: super::prompts::Prompts,
    connection: u64,
}

impl Drop for PanelGuard {
    fn drop(&mut self) {
        self.prompts.disconnected(self.connection);
    }
}

async fn handle(stream: UnixStream, daemon: Daemon, peer_pid: Option<i32>) -> std::io::Result<()> {
    static NEXT_CONNECTION: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
    let connection = NEXT_CONNECTION.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let _panel = PanelGuard { prompts: daemon.prompts.clone(), connection };
    let socket = stream.as_raw_fd();
    let (read, mut write_half) = stream.into_split();
    let mut lines = BufReader::new(read).lines();
    let mut role: Option<Role> = None;
    let mut events = daemon.events.subscribe();
    let mut _host: Option<HostGuard> = None;
    loop {
        tokio::select! {
            line = lines.next_line() => {
                let Some(line) = line? else { return Ok(()) };
                let response = respond(&daemon, &mut role, peer_pid, socket, connection, &line).await;
                if _host.is_none() && role == Some(Role::NativeHost) {
                    daemon.native_hosts.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                    _host = Some(HostGuard(daemon.native_hosts.clone()));
                }
                write(&mut write_half, &response).await?;
            }
            event = events.recv(), if role == Some(Role::Gui) => {
                if let Ok(e) = event {
                    write(&mut write_half, &Notification { jsonrpc: "2.0".into(), method: e.method, params: e.params }).await?;
                }
            }
        }
    }
}

async fn respond(
    daemon: &Daemon,
    role: &mut Option<Role>,
    peer_pid: Option<i32>,
    socket: RawFd,
    connection: u64,
    line: &str,
) -> Response {
    let request: Request = match serde_json::from_str(line) {
        Ok(r) => r,
        Err(e) => return Response::err(Value::Null, codes::PARSE, format!("JSON inválido: {e}")),
    };
    if request.jsonrpc != "2.0" {
        return Response::err(request.id, codes::INVALID_REQUEST, "jsonrpc deve ser \"2.0\"");
    }
    if request.method == "hello" {
        return match serde_json::from_value::<Hello>(request.params) {
            Ok(h) => {
                *role = Some(h.role);
                let legacy = h.role == Role::NativeHost
                    && h.origin.as_deref().is_some_and(omapasswd_proto::ipc::is_legacy_extension_origin);
                if legacy && !daemon.legacy_extension.swap(true, std::sync::atomic::Ordering::SeqCst) {
                    tracing::info!("extensão com o ID antigo conectada");
                    let _ = daemon
                        .events
                        .send(super::session::Event { method: "legacy_extension".into(), params: json!(null) });
                }
                Response::ok(request.id, json!({ "role": h.role, "version": env!("CARGO_PKG_VERSION") }))
            }
            Err(e) => Response::err(request.id, codes::INVALID_PARAMS, format!("hello inválido: {e}")),
        };
    }
    let Some(r) = *role else {
        return Response::err(request.id, codes::NO_HELLO, "a primeira chamada precisa ser hello");
    };
    if !roles::allowed(r, &request.method) {
        return Response::err(
            request.id,
            codes::NOT_ALLOWED,
            format!("{} não é permitido para esta conexão", request.method),
        );
    }
    if request.method == "prompt.get" {
        let id = request.params.get("id").and_then(Value::as_str).unwrap_or_default();
        if !daemon.prompts.claim(id, connection) {
            return Response::err(request.id, codes::NOT_FOUND, "o pedido já está em outra janela");
        }
    }
    if request.method == "prompt.answer" {
        let id = request.params.get("id").and_then(Value::as_str).unwrap_or_default();
        if !daemon.prompts.may_answer(id, connection) {
            return Response::ok(request.id, json!({ "delivered": false }));
        }
    }
    match daemon.call_from(r, peer_pid, socket, &request.method, &request.params).await {
        Ok(v) => Response::ok(request.id, v),
        Err(e) => Response::err(request.id, e.code, e.message),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_same_uid_is_authorized() {
        assert!(authorize_peer(1000, 1000));
        assert!(!authorize_peer(1001, 1000));
        assert!(!authorize_peer(0, 1000), "nem o root passa pelo socket do usuário");
    }
}
