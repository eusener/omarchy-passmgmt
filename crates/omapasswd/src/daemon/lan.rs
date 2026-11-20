//! Comparação de cabeças com outros dispositivos da conta na rede local.
//!
//! - **Escuta** em `0.0.0.0:47630` e aceita só dispositivos da mesma conta,
//!   autenticados pelo certificado de dispositivo (ver `omapasswd_core::lan`).
//! - **Descobre** pares com `avahi-browse` e se anuncia com `avahi-publish`
//!   (DNS-SD, `_omapasswd._tcp`), com um tag que só a conta reconhece.
//! - **Compara** ao descobrir um par, depois de cada sync (no máximo a cada 15
//!   minutos por par) e sob demanda. Consistente: registra a data. Fork:
//!   congela o cofre e guarda as duas cabeças assinadas como prova.
//! - **Firewall:** se um par anuncia mas não é alcançável, avisa e mostra a
//!   regra do ufw, sem alterar o firewall.
//!
//! Os dados para comparar são copiados do cache sob o lock da sessão; a
//! conversa em rede acontece sem o lock.

use std::collections::HashMap;
use std::net::SocketAddr;
use std::time::{Duration, Instant};

use omapasswd_core::crypto::device::DeviceRevocation;
use omapasswd_core::crypto::server_identity::SignedHead;
use omapasswd_core::crypto::sign::SigningPublicKey;
use omapasswd_core::lan::{self, LocalDevice, Trust};
use omapasswd_core::vault::fork::{self, Comparison};
use omapasswd_core::vault::itemlog::ItemEntry;
use serde_json::{Value, json};

use super::accounts;
use super::session::{Daemon, Event, OpenAccount};

/// Intervalo mínimo entre comparações automáticas com o mesmo par.
pub const MIN_INTERVAL: Duration = Duration::from_secs(15 * 60);

/// Estado da comparação na rede local, mostrado em "Integridade".
#[derive(Debug, Default, Clone)]
pub struct LanStatus {
    pub enabled: bool,
    pub listening: bool,
    pub peers_seen: usize,
    /// Pares anunciados, mas inalcançáveis: provável bloqueio no firewall.
    pub blocked: bool,
    pub last_error: Option<String>,
    pub last_compared: HashMap<String, Instant>,
    /// Pares da conta vistos pela descoberta.
    pub peers: Vec<SocketAddr>,
}

/// Depois de um sync, compara com os pares conhecidos que não foram
/// comparados nos últimos 15 minutos.
pub async fn compare_after_sync(daemon: &Daemon) {
    let due: Vec<SocketAddr> = {
        let s = daemon.session.lock().await;
        if !s.lan.enabled {
            return;
        }
        s.lan
            .peers
            .iter()
            .copied()
            .filter(|a| s.lan.last_compared.get(&a.to_string()).is_none_or(|t| t.elapsed() >= MIN_INTERVAL))
            .collect()
    };
    for addr in due {
        let result = compare_with(daemon, addr).await;
        let mut s = daemon.session.lock().await;
        match result {
            Ok(_) => {
                s.lan.last_compared.insert(addr.to_string(), Instant::now());
                s.lan.blocked = false;
            }
            Err(e) => {
                s.lan.blocked = e.contains("firewall") || e.contains("conectar");
                s.lan.last_error = Some(e);
            }
        }
    }
}

/// Comando sugerido para liberar a porta na rede local, sem executá-lo.
pub fn firewall_hint(port: u16) -> String {
    format!("sudo ufw allow from 192.168.0.0/16 to any port {port} proto tcp comment omapasswd")
}

/// Tudo de que uma comparação precisa, copiado do cache.
pub struct Snapshot {
    pub account_id: String,
    pub local: LocalDevice,
    pub account_key: SigningPublicKey,
    pub revocations: Vec<DeviceRevocation>,
    pub server_key: SigningPublicKey,
    pub heads: Vec<SignedHead>,
    pub entries: HashMap<String, Vec<ItemEntry>>,
}

impl Snapshot {
    pub fn of(acc: &OpenAccount) -> Option<Self> {
        let key = acc.device.device_signing_key(&acc.unlocked)?;
        let certificate = acc.device.device_certificate.clone()?;
        let cache = acc.store.cache();
        let revocations: Vec<DeviceRevocation> = cache
            .meta("revocations")
            .ok()
            .flatten()
            .and_then(|b| serde_json::from_slice::<Vec<Vec<u8>>>(&b).ok())
            .map(|l| l.iter().filter_map(|r| serde_json::from_slice(r).ok()).collect())
            .unwrap_or_default();
        let mut heads = Vec::new();
        let mut entries = HashMap::new();
        for v in cache.vaults().ok()? {
            if let Ok(Some((_, signed, _))) = cache.latest_server_head(&v.vault_id, "items")
                && let Ok(h) = serde_json::from_slice::<SignedHead>(&signed)
            {
                heads.push(h);
            }
            let list: Vec<ItemEntry> = cache
                .log_entries_from(&v.vault_id, "items", 0)
                .unwrap_or_default()
                .into_iter()
                .filter_map(|(_, b)| serde_json::from_slice(&b).ok())
                .collect();
            entries.insert(v.vault_id.clone(), list);
        }
        Some(Self {
            account_id: acc.device.account_id.clone(),
            local: LocalDevice { account_id: acc.device.account_id.clone(), certificate, key },
            account_key: acc.unlocked.public.sign.clone(),
            revocations,
            server_key: acc.device.server_key().ok()?,
            heads,
            entries,
        })
    }

    fn entries_between(&self, vault: &str, from: u64, to: u64) -> Vec<ItemEntry> {
        self.entries
            .get(vault)
            .map(|l| l.iter().filter(|e| e.seq > from && e.seq <= to).cloned().collect())
            .unwrap_or_default()
    }
}

/// Registra os resultados no cache da conta e avisa a GUI de um fork.
pub async fn record(daemon: &Daemon, account_id: &str, results: &[(String, Comparison)]) {
    let mut s = daemon.session.lock().await;
    let now = accounts::now_ms();
    let Some(acc) = s.accounts.get_mut(account_id) else { return };
    for (vault, c) in results {
        match c {
            Comparison::Consistent => {
                let _ = fork::record_comparison(acc.store.cache(), vault, now);
            }
            Comparison::Fork(proof) => {
                let _ = fork::record_fork(acc.store.cache(), proof);
                let _ = daemon.events.send(Event {
                    method: "fork".into(),
                    params: json!({ "vault_id": vault, "mine_seq": proof.mine.seq, "theirs_seq": proof.theirs.seq }),
                });
            }
            Comparison::NeedEntries { .. } => {}
        }
    }
}

/// Compara com o par em `addr`, para cada conta aberta. Devolve quantas
/// comparações terminaram (consistentes ou fork).
pub async fn compare_with(daemon: &Daemon, addr: SocketAddr) -> Result<usize, String> {
    let snapshots: Vec<Snapshot> = {
        let s = daemon.session.lock().await;
        s.accounts.values().filter_map(Snapshot::of).collect()
    };
    if snapshots.is_empty() {
        return Err("nenhuma conta destravada com chave de dispositivo".into());
    }
    let mut done = 0;
    for snap in snapshots {
        let stream = tokio::time::timeout(Duration::from_secs(5), tokio::net::TcpStream::connect(addr))
            .await
            .map_err(|_| "o outro dispositivo não respondeu (firewall?)".to_owned())?
            .map_err(|e| format!("não foi possível conectar: {e}"))?;
        let trust = Trust { account_key: &snap.account_key, revocations: &snap.revocations };
        let mut ch = match lan::connect(stream, &snap.local, &trust).await {
            Ok(ch) => ch,
            // O par pode ser de outra conta deste daemon; tenta a próxima.
            Err(_) => continue,
        };
        let results =
            lan::compare_session(&mut ch, &snap.server_key, &snap.heads, |v, f, t| snap.entries_between(v, f, t))
                .await
                .map_err(|e| e.to_string())?;
        done += results.len();
        record(daemon, &snap.account_id, &results).await;
    }
    Ok(done)
}

/// Escuta conexões de pares. Devolve erro se a porta não abrir.
pub async fn listen(daemon: Daemon, port: u16) -> std::io::Result<()> {
    let listener = tokio::net::TcpListener::bind(("0.0.0.0", port)).await?;
    listen_on(daemon, listener).await;
    Ok(())
}

/// Atende pares num socket já aberto.
pub async fn listen_on(daemon: Daemon, listener: tokio::net::TcpListener) {
    daemon.session.lock().await.lan.listening = true;
    loop {
        let Ok((stream, _)) = listener.accept().await else { continue };
        let daemon = daemon.clone();
        tokio::spawn(async move {
            let snapshots: Vec<Snapshot> = {
                let s = daemon.session.lock().await;
                s.accounts.values().filter_map(Snapshot::of).collect()
            };
            let chosen = std::sync::Mutex::new(None::<usize>);
            let ch = lan::accept(stream, |account| {
                let i = snapshots.iter().position(|s| s.account_id == account)?;
                *chosen.lock().expect("mutex") = Some(i);
                let s = &snapshots[i];
                Some((&s.local, Trust { account_key: &s.account_key, revocations: &s.revocations }))
            })
            .await;
            let (Ok(mut ch), Some(i)) = (ch, *chosen.lock().expect("mutex")) else { return };
            let snap = &snapshots[i];
            if let Ok(results) =
                lan::compare_session(&mut ch, &snap.server_key, &snap.heads, |v, f, t| snap.entries_between(v, f, t))
                    .await
            {
                record(&daemon, &snap.account_id, &results).await;
            }
        });
    }
}

/// Uma linha resolvida do `avahi-browse -rpt`: `=;iface;proto;nome;tipo;domínio;host;endereço;porta;"txt"`.
pub fn parse_avahi_line(line: &str) -> Option<(SocketAddr, String)> {
    let parts: Vec<&str> = line.split(';').collect();
    if parts.first() != Some(&"=") || parts.len() < 10 {
        return None;
    }
    let ip: std::net::IpAddr = parts[7].parse().ok()?;
    // IPv6 link-local vem sem o identificador da interface e não é conectável assim.
    if let std::net::IpAddr::V6(v6) = ip
        && v6.segments()[0] & 0xffc0 == 0xfe80
    {
        return None;
    }
    let port: u16 = parts[8].parse().ok()?;
    let tag = parts[9..].join(";").split('"').find_map(|t| t.strip_prefix("tag=").map(str::to_owned))?;
    Some((SocketAddr::new(ip, port), tag))
}

/// Anuncia e procura pares pelo avahi, e compara com os que forem da conta.
pub async fn discover(daemon: Daemon, port: u16) {
    let mut publisher: Option<tokio::process::Child> = None;
    let mut last_tag = String::new();
    let mut tick = tokio::time::interval(Duration::from_secs(60));
    loop {
        tick.tick().await;
        let keys: Vec<omapasswd_core::crypto::SymmetricKey> = {
            let s = daemon.session.lock().await;
            if !s.lan.enabled {
                continue;
            }
            s.accounts.values().map(|a| lan::discovery_key(&a.unlocked.local_key("lan"))).collect()
        };
        let Some(first) = keys.first() else {
            if let Some(mut p) = publisher.take() {
                let _ = p.kill().await;
            }
            continue;
        };
        // Reanuncia quando o tag da janela muda.
        let tag = lan::discovery_tag(first, accounts::now_ms());
        if tag != last_tag {
            if let Some(mut p) = publisher.take() {
                let _ = p.kill().await;
            }
            let name = format!("omapasswd-{}", &tag[..6]);
            publisher = tokio::process::Command::new("avahi-publish")
                .args(["-s", &name, lan::SERVICE, &port.to_string(), &format!("tag={tag}")])
                .stdout(std::process::Stdio::null())
                .stderr(std::process::Stdio::null())
                .kill_on_drop(true)
                .spawn()
                .ok();
            last_tag = tag;
        }
        let Ok(out) = tokio::process::Command::new("avahi-browse").args(["-rpt", lan::SERVICE]).output().await else {
            continue;
        };
        let now = accounts::now_ms();
        let peers: Vec<SocketAddr> = String::from_utf8_lossy(&out.stdout)
            .lines()
            .filter_map(parse_avahi_line)
            .filter(|(_, tag)| keys.iter().any(|k| lan::tag_matches(k, tag, now)))
            .map(|(addr, _)| addr)
            .filter(|addr| addr.port() != port || !addr.ip().is_loopback())
            .collect();
        {
            let mut s = daemon.session.lock().await;
            s.lan.peers_seen = peers.len();
            s.lan.peers = peers.clone();
        }
        for addr in peers {
            let recent = daemon
                .session
                .lock()
                .await
                .lan
                .last_compared
                .get(&addr.to_string())
                .is_some_and(|t| t.elapsed() < MIN_INTERVAL);
            if recent {
                continue;
            }
            let result = compare_with(&daemon, addr).await;
            let mut s = daemon.session.lock().await;
            match result {
                Ok(_) => {
                    s.lan.blocked = false;
                    s.lan.last_error = None;
                    s.lan.last_compared.insert(addr.to_string(), Instant::now());
                }
                Err(e) => {
                    s.lan.blocked = e.contains("firewall") || e.contains("conectar");
                    s.lan.last_error = Some(e);
                }
            }
        }
    }
}

/// Estado de integridade por cofre, para a tela "Integridade".
pub fn integrity(acc: &OpenAccount, lan: &LanStatus, port: u16) -> Value {
    let cache = acc.store.cache();
    let now = accounts::now_ms();
    let devices =
        cache.meta("device_count").ok().flatten().and_then(|b| b.try_into().ok()).map(u64::from_be_bytes).unwrap_or(1);
    let vaults: Vec<Value> = cache
        .vaults()
        .unwrap_or_default()
        .into_iter()
        .map(|v| {
            let head = |log: &str| {
                cache
                    .latest_server_head(&v.vault_id, log)
                    .ok()
                    .flatten()
                    .and_then(|(_, b, _)| serde_json::from_slice::<SignedHead>(&b).ok())
                    .and_then(|h| <[u8; 32]>::try_from(h.hash.as_slice()).ok())
                    .unwrap_or([0; 32])
            };
            json!({
                "vault_id": v.vault_id,
                "code": omapasswd_core::sync::integrity_code(&head("members"), &head("items")),
                "last_compared": fork::last_comparison(cache, &v.vault_id),
                "needs_comparison": fork::needs_comparison(cache, &v.vault_id, now),
                "fork": fork::fork_proof(cache, &v.vault_id)
                    .map(|p| json!({ "mine_seq": p.mine.seq, "theirs_seq": p.theirs.seq, "proof": p })),
                "frozen": v.frozen,
            })
        })
        .collect();
    json!({
        "account_id": acc.device.account_id,
        "single_device": devices <= 1,
        "lan": {
            "enabled": lan.enabled,
            "listening": lan.listening,
            "peers_seen": lan.peers_seen,
            "blocked": lan.blocked,
            "firewall_hint": lan.blocked.then(|| firewall_hint(port)),
            "last_error": lan.last_error,
        },
        "vaults": vaults,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_resolved_avahi_lines() {
        let line = "=;wlan0;IPv4;omapasswd-a1b2c3;_omapasswd._tcp;local;notebook.local;192.168.1.20;47630;\"tag=a1b2c3d4e5f60718\"";
        let (addr, tag) = parse_avahi_line(line).unwrap();
        assert_eq!(addr.to_string(), "192.168.1.20:47630");
        assert_eq!(tag, "a1b2c3d4e5f60718");
        assert!(parse_avahi_line("+;wlan0;IPv4;x;_omapasswd._tcp;local").is_none(), "linha não resolvida");
        // Saída real do avahi nesta máquina: link-local sem interface é ignorado.
        let ll = "=;veth610b072;IPv6;omapasswd-a1b2c3;_omapasswd._tcp;local;ideapad.local;fe80::80d3:d5ff:fe27:bd68;47630;\"tag=a1b2c3d4e5f60718\"";
        assert!(parse_avahi_line(ll).is_none());
        assert!(firewall_hint(47630).contains("port 47630"));
    }
}
