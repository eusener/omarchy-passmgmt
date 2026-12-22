//! Agente SSH: o socket `$XDG_RUNTIME_DIR/omapasswd/ssh-agent.sock` fala o
//! protocolo do ssh-agent e só expõe as chaves marcadas "usar no agente".
//!
//! - Cada assinatura pede confirmação, com a chave, o processo e o host de
//!   destino (extensão `session-bind@openssh.com`, com a assinatura do host
//!   conferida). "Lembrar até travar" vale para (chave, host, sessão de
//!   terminal); a sessão é identificada pelo líder e o `starttime` dele, que
//!   um PID reaproveitado não herda.
//! - Pedidos que chegam por encaminhamento (`ForwardAgent`) são recusados, a
//!   não ser que a chave permita, e então pedem confirmação a cada uso,
//!   mostrando o host intermediário e o de destino.
//! - Com o cofre travado, o agente pede o desbloqueio e espera.

use std::collections::HashSet;
use std::os::fd::{AsRawFd, RawFd};

use omapasswd_core::vault::item::{ItemData, SshKey};
use omapasswd_core::vault::ssh;
use serde_json::json;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{UnixListener, UnixStream};

use super::prompts::Group;
use super::session::Daemon;
use super::terminal::{TerminalId, terminal_of};

const FAILURE: u8 = 5;
const SUCCESS: u8 = 6;
const REQUEST_IDENTITIES: u8 = 11;
const IDENTITIES_ANSWER: u8 = 12;
const SIGN_REQUEST: u8 = 13;
const SIGN_RESPONSE: u8 = 14;
const EXTENSION: u8 = 27;
const MAX_MESSAGE: usize = 256 * 1024;

/// Aprovações lembradas: (impressão digital da chave, do host, sessão de terminal).
pub type Approvals = HashSet<(String, String, TerminalId)>;

/// Um vínculo de sessão informado pelo cliente SSH.
#[derive(Debug, Clone)]
struct Bind {
    host_key: Vec<u8>,
    forwarding: bool,
}

/// Quem abriu a conexão com o agente.
#[derive(Debug, Clone)]
struct Peer {
    pid: Option<i32>,
    name: String,
    terminal: Option<TerminalId>,
}

impl Peer {
    fn of(pid: Option<i32>) -> Peer {
        let name = pid
            .and_then(|p| std::fs::read_to_string(format!("/proc/{p}/comm")).ok())
            .map(|s| s.trim().to_owned())
            .unwrap_or_else(|| "?".into());
        Peer { pid, name, terminal: pid.and_then(terminal_of) }
    }
}

struct Reader<'a>(&'a [u8]);

impl<'a> Reader<'a> {
    fn u32(&mut self) -> Option<u32> {
        let (head, rest) = self.0.split_at_checked(4)?;
        self.0 = rest;
        Some(u32::from_be_bytes(head.try_into().ok()?))
    }
    fn string(&mut self) -> Option<&'a [u8]> {
        let len = self.u32()? as usize;
        let (head, rest) = self.0.split_at_checked(len)?;
        self.0 = rest;
        Some(head)
    }
    fn bool(&mut self) -> Option<bool> {
        let (&b, rest) = self.0.split_first()?;
        self.0 = rest;
        Some(b != 0)
    }
}

fn put_string(out: &mut Vec<u8>, s: &[u8]) {
    out.extend((s.len() as u32).to_be_bytes());
    out.extend_from_slice(s);
}

/// Arquivo `known_hosts` para dar nome aos hosts (os testes usam outro).
fn known_hosts() -> std::path::PathBuf {
    if cfg!(debug_assertions)
        && let Some(p) = std::env::var_os("OMAPASSWD_SSH_KNOWN_HOSTS")
    {
        return p.into();
    }
    std::path::PathBuf::from(std::env::var_os("HOME").unwrap_or_default()).join(".ssh/known_hosts")
}

/// Nome do host pela chave, no `known_hosts` (entradas com hash não têm nome legível).
pub fn host_name(host_key: &[u8], known_hosts: &std::path::Path) -> Option<String> {
    use base64::Engine;
    let text = std::fs::read_to_string(known_hosts).ok()?;
    for line in text.lines() {
        let mut parts = line.split_whitespace();
        let mut hosts = parts.next()?;
        if hosts.starts_with('#') || hosts.is_empty() {
            continue;
        }
        if hosts.starts_with('@') {
            if hosts == "@revoked" || hosts == "@cert-authority" {
                continue;
            }
            hosts = parts.next()?;
        }
        let (_, Some(key)) = (parts.next(), parts.next()) else { continue };
        if hosts.starts_with("|1|") {
            continue;
        }
        if base64::engine::general_purpose::STANDARD.decode(key).ok().as_deref() == Some(host_key) {
            return hosts.split(',').next().map(str::to_owned);
        }
    }
    None
}

fn describe(bind: Option<&Bind>) -> (Option<String>, Option<String>) {
    match bind {
        Some(b) => (host_name(&b.host_key, &known_hosts()), ssh::blob_fingerprint(&b.host_key)),
        None => (None, None),
    }
}

/// O namespace de uma assinatura `SSHSIG` (`git` ao assinar commits).
fn sshsig_namespace(data: &[u8]) -> Option<String> {
    let rest = data.strip_prefix(b"SSHSIG")?;
    let ns = Reader(rest).string()?;
    Some(String::from_utf8_lossy(ns).into_owned())
}

/// Destrava antes de usar as chaves, pedindo ao usuário se for preciso.
async fn ensure_unlocked(d: &Daemon) -> bool {
    let _ = d.ask_unlock("ssh").await;
    !d.session.lock().await.locked()
}

async fn agent_keys(d: &Daemon) -> Vec<(String, SshKey, Vec<u8>)> {
    let s = d.session.lock().await;
    let mut out = Vec::new();
    for acc in s.accounts.values() {
        for vault in acc.store.vault_ids() {
            for item in acc.store.list_items(&vault).unwrap_or_default() {
                if let ItemData::SshKey(k) = &item.data
                    && k.use_in_agent
                    && let Ok(blob) = ssh::public_blob(k)
                {
                    out.push((item.title.clone(), k.clone(), blob));
                }
            }
        }
    }
    out
}

async fn identities(d: &Daemon) -> Vec<u8> {
    let keys = if ensure_unlocked(d).await { agent_keys(d).await } else { Vec::new() };
    let mut out = vec![IDENTITIES_ANSWER];
    out.extend((keys.len() as u32).to_be_bytes());
    for (title, key, blob) in &keys {
        put_string(&mut out, blob);
        let comment = ssh::comment(key);
        put_string(&mut out, if comment.is_empty() { title.as_bytes() } else { comment.as_bytes() });
    }
    out
}

async fn sign(
    d: &Daemon,
    peer: &Peer,
    socket: RawFd,
    binds: &[Bind],
    blob: &[u8],
    data: &[u8],
    flags: u32,
) -> Option<Vec<u8>> {
    if !ensure_unlocked(d).await {
        return None;
    }
    let (title, key, _) = agent_keys(d).await.into_iter().find(|(_, _, b)| b == blob)?;
    let forwarding = binds.iter().find(|b| b.forwarding);
    let forwarded = forwarding.is_some();
    if forwarded && !key.allow_forwarding {
        tracing::warn!(key = %key.fingerprint, "pedido encaminhado recusado: a chave não permite encaminhamento");
        return None;
    }
    let (host, host_fp) = describe(binds.last());
    let (via, via_fp) = describe(forwarding);
    let remembered = peer.terminal.clone().map(|t| (key.fingerprint.clone(), host_fp.clone().unwrap_or_default(), t));
    let known = match (&remembered, forwarded) {
        (Some(r), false) => d.session.lock().await.ssh_approvals.contains(r),
        _ => false,
    };
    if !known {
        let details = json!({
            "key": title,
            "fingerprint": key.fingerprint,
            "host": host.clone().or(host_fp.clone()),
            "host_fingerprint": host_fp,
            "via": via.or(via_fp),
            "forwarded": forwarded,
            "process": peer.name,
            "pid": peer.pid,
            "namespace": sshsig_namespace(data),
            // Encaminhados pedem confirmação a cada uso.
            "can_remember": !forwarded && remembered.is_some(),
        });
        let group = remembered.clone().filter(|_| !forwarded).map(Group::Ssh);
        let (answer, epoch) = d
            .ask("ssh.sign", details, group, socket)
            .await
            .map_err(|e| tracing::warn!(%e, key = %key.fingerprint, "assinatura SSH não aprovada"))
            .ok()?;
        if !super::prompts::approved(&answer) {
            return None;
        }
        // A cópia da chave sobrevive à trava; a aprovação, não.
        let mut s = d.session.lock().await;
        if !s.still_granted(epoch) {
            return None;
        }
        if super::prompts::remember(&answer)
            && !forwarded
            && let Some(r) = remembered
        {
            s.ssh_approvals.insert(r);
        }
    }
    let sig = ssh::sign(&key, data, flags).map_err(|e| tracing::warn!(%e, "assinatura SSH")).ok()?;
    let mut out = vec![SIGN_RESPONSE];
    put_string(&mut out, &sig);
    Some(out)
}

async fn respond(d: &Daemon, peer: &Peer, socket: RawFd, binds: &mut Vec<Bind>, msg: &[u8]) -> Vec<u8> {
    let Some((&kind, body)) = msg.split_first() else { return vec![FAILURE] };
    let mut r = Reader(body);
    match kind {
        REQUEST_IDENTITIES => identities(d).await,
        SIGN_REQUEST => {
            let (Some(blob), Some(data), Some(flags)) = (r.string(), r.string(), r.u32()) else { return vec![FAILURE] };
            sign(d, peer, socket, binds, blob, data, flags).await.unwrap_or_else(|| vec![FAILURE])
        }
        EXTENSION => {
            if r.string() != Some(b"session-bind@openssh.com") {
                return vec![FAILURE];
            }
            let (Some(host_key), Some(session_id), Some(signature), Some(forwarding)) =
                (r.string(), r.string(), r.string(), r.bool())
            else {
                return vec![FAILURE];
            };
            // A assinatura do host sobre a sessão impede um cliente de inventar o destino.
            if !ssh::verify_host_signature(host_key, session_id, signature) {
                return vec![FAILURE];
            }
            binds.push(Bind { host_key: host_key.to_vec(), forwarding });
            vec![SUCCESS]
        }
        // Acrescentar, remover ou travar chaves pelo agente não é suportado: elas vivem no cofre.
        _ => vec![FAILURE],
    }
}

async fn handle(mut stream: UnixStream, d: Daemon, peer: Peer) -> std::io::Result<()> {
    let mut binds = Vec::new();
    loop {
        let mut len = [0u8; 4];
        if stream.read_exact(&mut len).await.is_err() {
            return Ok(());
        }
        let len = u32::from_be_bytes(len) as usize;
        if len == 0 || len > MAX_MESSAGE {
            return Ok(());
        }
        let mut msg = vec![0u8; len];
        stream.read_exact(&mut msg).await?;
        let reply = respond(&d, &peer, stream.as_raw_fd(), &mut binds, &msg).await;
        stream.write_all(&(reply.len() as u32).to_be_bytes()).await?;
        stream.write_all(&reply).await?;
    }
}

/// Aceita conexões do mesmo usuário para sempre.
pub async fn serve(listener: UnixListener, d: Daemon) {
    let own_uid = unsafe { libc::getuid() };
    loop {
        let Ok((stream, _)) = listener.accept().await else { continue };
        let cred = stream.peer_cred().ok();
        if !super::server::authorize_peer(cred.as_ref().map(|c| c.uid()).unwrap_or(u32::MAX), own_uid) {
            continue;
        }
        let peer = Peer::of(cred.and_then(|c| c.pid()));
        let d = d.clone();
        tokio::spawn(async move {
            if let Err(e) = handle(stream, d, peer).await {
                tracing::debug!(%e, "conexão do agente SSH encerrada");
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_hosts_from_known_hosts_and_reads_sshsig_namespaces() {
        use base64::Engine;
        let dir = tempfile::tempdir().unwrap();
        let key = ssh::generate(ssh::KeyType::Ed25519, "host").unwrap();
        let blob = ssh::public_blob(&key).unwrap();
        let b64 = base64::engine::general_purpose::STANDARD.encode(&blob);
        let path = dir.path().join("known_hosts");
        std::fs::write(
            &path,
            format!("# comentário\n|1|abc|def ssh-ed25519 {b64}\nvps.exemplo.com,203.0.113.7 ssh-ed25519 {b64}\n"),
        )
        .unwrap();
        assert_eq!(host_name(&blob, &path).as_deref(), Some("vps.exemplo.com"));
        assert_eq!(host_name(b"outra", &path), None);
        let mut data = b"SSHSIG".to_vec();
        put_string(&mut data, b"git");
        assert_eq!(sshsig_namespace(&data).as_deref(), Some("git"));
        assert_eq!(sshsig_namespace(b"outra coisa"), None);
    }
}
