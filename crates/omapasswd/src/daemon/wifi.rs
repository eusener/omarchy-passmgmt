//! Backup e restauração das redes Wi-Fi do sistema.
//!
//! Com o NetworkManager, tudo vai pelo D-Bus: o polkit decide se o usuário
//! pode ler as senhas e criar conexões, e pede a senha dele quando precisa.
//! Com o iwd, a lista vem do D-Bus (sem senhas) e as senhas e a gravação
//! passam pelo `omapasswd-wifi-helper`, executado via pkexec.
//!
//! O cofre só fica travado nos trechos que tocam nele: a espera pela
//! autorização do sistema acontece com a sessão livre.

use std::collections::{BTreeSet, HashMap};
use std::process::Stdio;

use omapasswd_core::vault::item::{Item, ItemData, WifiNetwork, WifiSecurity};
use omapasswd_proto::ipc::codes;
use serde::Deserialize;
use serde_json::{Value, json};
use tokio::io::AsyncWriteExt;
use tokio::process::Command;
use zbus::proxy::MethodFlags;
use zbus::{Connection, OwnedObjectPath, OwnedVariant, Proxy, Variant};

use super::accounts::now_ms;
use super::session::{Daemon, MethodError, MethodResult, Session};

const NM: &str = "org.freedesktop.NetworkManager";
const NM_SETTINGS: &str = "/org/freedesktop/NetworkManager/Settings";
const IWD: &str = "net.connman.iwd";
const HELPER: &str = "/usr/lib/omapasswd/omapasswd-wifi-helper";

fn err(code: i64, message: impl Into<String>) -> MethodError {
    MethodError::new(code, message)
}

fn internal(e: impl std::fmt::Display) -> MethodError {
    err(codes::INTERNAL, e.to_string())
}

const DENIED_MSG: &str = "a autorização do sistema foi negada ou cancelada; nenhuma rede foi alterada";

fn dbus_error(e: zbus::Error) -> MethodError {
    match &e {
        zbus::Error::MethodError(name, msg, _) if name.as_str().ends_with("PermissionDenied") => {
            err(codes::DENIED, format!("{DENIED_MSG} ({})", msg.clone().unwrap_or_default()))
        }
        _ => err(codes::UNAVAILABLE, format!("gerenciador de rede: {e}")),
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Backend {
    NetworkManager,
    Iwd,
}

impl Backend {
    fn name(self) -> &'static str {
        match self {
            Backend::NetworkManager => "networkmanager",
            Backend::Iwd => "iwd",
        }
    }
}

/// Uma rede configurada no sistema. `password` só vem preenchido depois de
/// pedir as senhas; `unavailable` explica por que a senha não pode ir para o cofre.
#[derive(Debug, Clone)]
pub struct SystemNetwork {
    pub ssid: String,
    pub security: Option<WifiSecurity>,
    pub hidden: bool,
    pub password: Option<String>,
    pub unavailable: Option<&'static str>,
    /// Caminho D-Bus da conexão no NetworkManager.
    nm_path: Option<OwnedObjectPath>,
}

/// Com `OMAPASSWD_WIFI_HELPER` (só em builds de depuração), o helper roda
/// direto, sem pkexec, e o iwd é simulado por ele: assim os testes cobrem o
/// caminho do iwd numa máquina com NetworkManager.
fn test_helper() -> Option<String> {
    #[cfg(debug_assertions)]
    if let Ok(h) = std::env::var("OMAPASSWD_WIFI_HELPER") {
        return Some(h);
    }
    None
}

async fn system_bus() -> Result<Connection, MethodError> {
    Connection::system().await.map_err(|e| err(codes::UNAVAILABLE, format!("barramento do sistema: {e}")))
}

async fn has_owner(conn: &Connection, name: &str) -> bool {
    let Ok(proxy) = Proxy::new(conn, "org.freedesktop.DBus", "/org/freedesktop/DBus", "org.freedesktop.DBus").await
    else {
        return false;
    };
    proxy.call::<_, _, bool>("NameHasOwner", &(name,)).await.unwrap_or(false)
}

/// O gerenciador ativo. O NetworkManager vem primeiro: quando ele usa o iwd
/// por baixo, quem guarda os perfis é ele.
pub async fn detect() -> Option<Backend> {
    if test_helper().is_some() {
        return Some(Backend::Iwd);
    }
    let conn = Connection::system().await.ok()?;
    if has_owner(&conn, NM).await {
        Some(Backend::NetworkManager)
    } else if has_owner(&conn, IWD).await {
        Some(Backend::Iwd)
    } else {
        None
    }
}

// ---------- NetworkManager ----------

type Settings = HashMap<String, HashMap<String, OwnedVariant>>;

fn get<'a>(s: &'a Settings, section: &str, key: &str) -> Option<&'a OwnedVariant> {
    s.get(section)?.get(key)
}

fn nm_network(path: OwnedObjectPath, s: &Settings) -> Option<SystemNetwork> {
    let kind = get(s, "connection", "type").and_then(|v| <&str>::try_from(v).ok())?;
    if kind != "802-11-wireless" {
        return None;
    }
    let mode = get(s, "802-11-wireless", "mode").and_then(|v| <&str>::try_from(v).ok()).unwrap_or("infrastructure");
    if mode != "infrastructure" {
        return None;
    }
    let ssid_bytes: Vec<u8> =
        get(s, "802-11-wireless", "ssid").and_then(|v| v.try_clone().ok()).and_then(|v| Vec::<u8>::try_from(v).ok())?;
    let hidden = get(s, "802-11-wireless", "hidden").and_then(|v| bool::try_from(v).ok()).unwrap_or(false);
    let mut n = SystemNetwork {
        ssid: String::new(),
        security: None,
        hidden,
        password: None,
        unavailable: None,
        nm_path: Some(path),
    };
    match String::from_utf8(ssid_bytes) {
        Ok(ssid) => n.ssid = ssid,
        Err(e) => {
            n.ssid = String::from_utf8_lossy(e.as_bytes()).into_owned();
            n.unavailable = Some("ssid");
            return Some(n);
        }
    }
    let key_mgmt = get(s, "802-11-wireless-security", "key-mgmt").and_then(|v| <&str>::try_from(v).ok());
    n.security = match key_mgmt {
        None => Some(WifiSecurity::Open),
        Some("wpa-psk") => Some(WifiSecurity::WpaPsk),
        Some("sae") => Some(WifiSecurity::Sae),
        Some(_) => None,
    };
    if n.security.is_none() {
        n.unavailable = Some("unsupported");
        return Some(n);
    }
    // psk-flags: 1 = guardada pelo agente do usuário, 2 = nunca guardada.
    let flags = get(s, "802-11-wireless-security", "psk-flags").and_then(|v| u32::try_from(v).ok()).unwrap_or(0);
    if n.security != Some(WifiSecurity::Open) && flags & 0b11 != 0 {
        n.unavailable = Some("agent");
    }
    Some(n)
}

async fn nm_connection<'a>(conn: &Connection, path: &'a OwnedObjectPath) -> Result<Proxy<'a>, MethodError> {
    Proxy::new(conn, NM, path.as_ref(), "org.freedesktop.NetworkManager.Settings.Connection").await.map_err(dbus_error)
}

async fn nm_list(conn: &Connection) -> Result<Vec<SystemNetwork>, MethodError> {
    let settings =
        Proxy::new(conn, NM, NM_SETTINGS, "org.freedesktop.NetworkManager.Settings").await.map_err(dbus_error)?;
    let paths: Vec<OwnedObjectPath> = settings.call("ListConnections", &()).await.map_err(dbus_error)?;
    let mut out = Vec::new();
    let mut seen = BTreeSet::new();
    for path in paths {
        let c = nm_connection(conn, &path).await?;
        let Ok(s) = c.call::<_, _, Settings>("GetSettings", &()).await else { continue };
        if let Some(n) = nm_network(path.clone(), &s)
            && seen.insert(n.ssid.clone())
        {
            out.push(n);
        }
    }
    out.sort_by_key(|a| a.ssid.to_lowercase());
    Ok(out)
}

async fn nm_secret(conn: &Connection, n: &SystemNetwork) -> Result<Option<String>, MethodError> {
    if n.security == Some(WifiSecurity::Open) {
        return Ok(Some(String::new()));
    }
    let Some(path) = &n.nm_path else { return Ok(None) };
    let c = nm_connection(conn, path).await?;
    let secrets: Option<Settings> = c
        .call_with_flags("GetSecrets", MethodFlags::ALLOW_INTERACTIVE_AUTH, &("802-11-wireless-security",))
        .await
        .map_err(dbus_error)?;
    Ok(secrets
        .as_ref()
        .and_then(|s| get(s, "802-11-wireless-security", "psk"))
        .and_then(|v| <&str>::try_from(v).ok())
        .map(str::to_owned))
}

fn v<'a>(x: impl Into<Variant<'a>>) -> OwnedVariant {
    OwnedVariant::try_from(x.into()).expect("valor simples")
}

fn uuid() -> Result<String, MethodError> {
    let h = omapasswd_core::crypto::account::new_id().map_err(internal)?;
    // UUID versão 4: os bits de versão e variante no lugar.
    let mut b: Vec<char> = h.chars().collect();
    b[12] = '4';
    b[16] = ['8', '9', 'a', 'b'][usize::from_str_radix(&b[16].to_string(), 16).unwrap_or(0) % 4];
    let s: String = b.into_iter().collect();
    Ok(format!("{}-{}-{}-{}-{}", &s[0..8], &s[8..12], &s[12..16], &s[16..20], &s[20..32]))
}

/// Aplica a segurança e a senha do cofre sobre as configurações de uma conexão.
fn nm_apply(s: &mut Settings, w: &WifiNetwork) {
    let wireless = s.entry("802-11-wireless".into()).or_default();
    wireless.insert("ssid".into(), v(w.ssid.as_bytes().to_vec()));
    wireless.insert("hidden".into(), v(w.hidden));
    match w.security {
        WifiSecurity::Open => {
            s.remove("802-11-wireless-security");
        }
        sec => {
            let key_mgmt = if sec == WifiSecurity::Sae { "sae" } else { "wpa-psk" };
            let security = s.entry("802-11-wireless-security".into()).or_default();
            security.insert("key-mgmt".into(), v(key_mgmt));
            security.insert("psk".into(), v(w.password.as_str()));
            security.insert("psk-flags".into(), v(0u32));
        }
    }
}

async fn nm_add(conn: &Connection, w: &WifiNetwork) -> Result<(), MethodError> {
    let mut s: Settings = HashMap::new();
    let connection = s.entry("connection".into()).or_default();
    connection.insert("id".into(), v(w.ssid.as_str()));
    connection.insert("uuid".into(), v(uuid()?.as_str()));
    connection.insert("type".into(), v("802-11-wireless"));
    connection.insert("autoconnect".into(), v(true));
    s.entry("802-11-wireless".into()).or_default().insert("mode".into(), v("infrastructure"));
    s.entry("ipv4".into()).or_default().insert("method".into(), v("auto"));
    s.entry("ipv6".into()).or_default().insert("method".into(), v("auto"));
    nm_apply(&mut s, w);
    let settings =
        Proxy::new(conn, NM, NM_SETTINGS, "org.freedesktop.NetworkManager.Settings").await.map_err(dbus_error)?;
    let _: Option<OwnedObjectPath> = settings
        .call_with_flags("AddConnection", MethodFlags::ALLOW_INTERACTIVE_AUTH, &(s,))
        .await
        .map_err(dbus_error)?;
    Ok(())
}

/// Troca só a segurança e a senha de uma conexão existente; IP, DNS e o
/// resto do que o usuário configurou continuam como estavam.
async fn nm_update(conn: &Connection, path: &OwnedObjectPath, w: &WifiNetwork) -> Result<(), MethodError> {
    let c = nm_connection(conn, path).await?;
    let mut s: Settings = c.call("GetSettings", &()).await.map_err(dbus_error)?;
    nm_apply(&mut s, w);
    let _: Option<()> =
        c.call_with_flags("Update", MethodFlags::ALLOW_INTERACTIVE_AUTH, &(s,)).await.map_err(dbus_error)?;
    Ok(())
}

// ---------- iwd ----------

async fn iwd_list(conn: &Connection) -> Result<Vec<SystemNetwork>, MethodError> {
    type Objects = HashMap<OwnedObjectPath, HashMap<String, HashMap<String, OwnedVariant>>>;
    let om = Proxy::new(conn, IWD, "/", "org.freedesktop.DBus.ObjectManager").await.map_err(dbus_error)?;
    let objects: Objects = om.call("GetManagedObjects", &()).await.map_err(dbus_error)?;
    let mut out = Vec::new();
    for ifaces in objects.values() {
        let Some(k) = ifaces.get("net.connman.iwd.KnownNetwork") else { continue };
        let Some(name) = k.get("Name").and_then(|v| <&str>::try_from(v).ok()) else { continue };
        let kind = k.get("Type").and_then(|v| <&str>::try_from(v).ok()).unwrap_or("");
        let security = match kind {
            "open" => Some(WifiSecurity::Open),
            "psk" => Some(WifiSecurity::WpaPsk),
            _ => None,
        };
        out.push(SystemNetwork {
            ssid: name.to_owned(),
            security,
            hidden: k.get("Hidden").and_then(|v| bool::try_from(v).ok()).unwrap_or(false),
            password: None,
            unavailable: security.is_none().then_some("unsupported"),
            nm_path: None,
        });
    }
    out.sort_by_key(|a| a.ssid.to_lowercase());
    Ok(out)
}

/// Roda o helper (via pkexec) e devolve o JSON que ele imprime.
async fn helper(command: &str, input: Option<Value>) -> Result<Value, MethodError> {
    let mut cmd = match test_helper() {
        Some(h) => Command::new(h),
        None => {
            let mut c = Command::new("pkexec");
            c.arg(HELPER);
            c
        }
    };
    cmd.arg(command).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).kill_on_drop(true);
    let mut child = match cmd.spawn() {
        Ok(c) => c,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            return Err(err(codes::UNAVAILABLE, "pkexec não encontrado: instale o polkit"));
        }
        Err(e) => return Err(internal(e)),
    };
    let mut stdin = child.stdin.take().expect("stdin");
    if let Some(input) = input {
        stdin.write_all(input.to_string().as_bytes()).await.map_err(internal)?;
    }
    drop(stdin);
    let out = child.wait_with_output().await.map_err(internal)?;
    match out.status.code() {
        Some(0) => serde_json::from_slice(&out.stdout).map_err(|e| internal(format!("resposta do helper: {e}"))),
        // pkexec: 126 = diálogo cancelado ou senha errada, 127 = não autorizado.
        Some(126 | 127) => Err(err(codes::DENIED, DENIED_MSG)),
        _ => Err(err(codes::INTERNAL, format!("helper do Wi-Fi: {}", String::from_utf8_lossy(&out.stderr).trim()))),
    }
}

#[derive(Deserialize)]
struct HelperProfile {
    ssid: String,
    security: String,
    #[serde(default)]
    passphrase: Option<String>,
    #[serde(default)]
    psk: Option<String>,
    #[serde(default)]
    hidden: bool,
}

async fn helper_read() -> Result<Vec<SystemNetwork>, MethodError> {
    let out = helper("read", None).await?;
    let profiles: Vec<HelperProfile> = serde_json::from_value(out["networks"].clone()).map_err(internal)?;
    Ok(profiles
        .into_iter()
        .map(|p| SystemNetwork {
            security: Some(if p.security == "open" { WifiSecurity::Open } else { WifiSecurity::WpaPsk }),
            password: Some(p.passphrase.or(p.psk).unwrap_or_default()),
            ssid: p.ssid,
            hidden: p.hidden,
            unavailable: None,
            nm_path: None,
        })
        .collect())
}

// ---------- comum ----------

/// As redes do sistema, sem senhas.
async fn list(backend: Backend) -> Result<Vec<SystemNetwork>, MethodError> {
    match backend {
        Backend::Iwd if test_helper().is_some() => {
            let mut nets = helper_read().await?;
            nets.iter_mut().for_each(|n| n.password = None);
            Ok(nets)
        }
        Backend::Iwd => iwd_list(&system_bus().await?).await,
        Backend::NetworkManager => nm_list(&system_bus().await?).await,
    }
}

/// As redes pedidas, com senha quando o sistema a entrega.
async fn with_secrets(backend: Backend, ssids: &BTreeSet<String>) -> Result<Vec<SystemNetwork>, MethodError> {
    match backend {
        Backend::Iwd => {
            let known: BTreeSet<String> = list(backend).await?.into_iter().map(|n| n.ssid).collect();
            let mut nets = helper_read().await?;
            nets.retain(|n| ssids.contains(&n.ssid) && known.contains(&n.ssid));
            Ok(nets)
        }
        Backend::NetworkManager => {
            let conn = system_bus().await?;
            let mut out = Vec::new();
            for mut n in nm_list(&conn).await?.into_iter().filter(|n| ssids.contains(&n.ssid)) {
                if n.unavailable.is_none() {
                    n.password = nm_secret(&conn, &n).await?;
                    if n.password.is_none() {
                        n.unavailable = Some("agent");
                    }
                }
                out.push(n);
            }
            Ok(out)
        }
    }
}

fn security_str(s: Option<WifiSecurity>) -> &'static str {
    match s {
        Some(WifiSecurity::Open) => "open",
        Some(WifiSecurity::WpaPsk) => "wpa_psk",
        Some(WifiSecurity::Sae) => "sae",
        None => "unsupported",
    }
}

/// Redes Wi-Fi dos cofres destravados: (cofre, item, rede, pode gravar).
fn vault_networks(s: &Session) -> Result<Vec<(String, Item, bool)>, MethodError> {
    let mut out = Vec::new();
    for acc in s.accounts.values() {
        for vault in acc.store.vault_ids() {
            let writable = super::sharing::vault_info(acc, &vault).0 != Some("read");
            for item in acc.store.list_items(&vault).map_err(internal)? {
                if matches!(item.data, ItemData::WifiNetwork(_)) {
                    out.push((vault.clone(), item, writable));
                }
            }
        }
    }
    Ok(out)
}

fn wifi(item: &Item) -> &WifiNetwork {
    match &item.data {
        ItemData::WifiNetwork(w) => w,
        _ => unreachable!("só itens Wi-Fi"),
    }
}

fn require_unlocked(s: &Session) -> Result<(), MethodError> {
    if s.locked() { Err(err(codes::LOCKED, "cofre travado")) } else { Ok(()) }
}

/// `wifi.status` → o gerenciador ativo, as redes do sistema e as do cofre.
pub async fn status(d: &Daemon) -> MethodResult {
    let vault = {
        let s = d.session.lock().await;
        require_unlocked(&s)?;
        vault_networks(&s)?
    };
    let Some(backend) = detect().await else {
        return Ok(json!({ "backend": null, "system": [], "vault": vault_json(&vault, &BTreeSet::new()) }));
    };
    let system = list(backend).await?;
    let in_vault: BTreeSet<&str> = vault.iter().map(|(_, i, _)| wifi(i).ssid.as_str()).collect();
    let on_system: BTreeSet<String> = system.iter().map(|n| n.ssid.clone()).collect();
    let system_json: Vec<Value> = system
        .iter()
        .map(|n| {
            json!({
                "ssid": n.ssid,
                "security": security_str(n.security),
                "hidden": n.hidden,
                "available": n.unavailable.is_none(),
                "unavailable_reason": n.unavailable,
                "in_vault": in_vault.contains(n.ssid.as_str()),
            })
        })
        .collect();
    Ok(json!({ "backend": backend.name(), "system": system_json, "vault": vault_json(&vault, &on_system) }))
}

fn vault_json(vault: &[(String, Item, bool)], on_system: &BTreeSet<String>) -> Vec<Value> {
    vault
        .iter()
        .map(|(v, item, _)| {
            let w = wifi(item);
            json!({
                "vault_id": v,
                "id": item.id,
                "title": item.title,
                "ssid": w.ssid,
                "security": security_str(Some(w.security)),
                "hidden": w.hidden,
                "on_system": on_system.contains(&w.ssid),
            })
        })
        .collect()
}

#[derive(Deserialize)]
struct BackupParams {
    vault: String,
    ssids: Vec<String>,
}

/// `wifi.backup {vault, ssids}`: guarda as redes escolhidas. Uma rede que já
/// está no cofre é atualizada onde está, em vez de duplicada.
pub async fn backup(d: &Daemon, p: &Value) -> MethodResult {
    let p: BackupParams = serde_json::from_value(p.clone()).map_err(|e| err(codes::INVALID_PARAMS, e.to_string()))?;
    {
        let s = d.session.lock().await;
        require_unlocked(&s)?;
    }
    let backend =
        detect().await.ok_or_else(|| err(codes::UNAVAILABLE, "nenhum gerenciador de rede suportado encontrado"))?;
    let wanted: BTreeSet<String> = p.ssids.into_iter().collect();
    let nets = with_secrets(backend, &wanted).await?;

    let mut s = d.session.lock().await;
    require_unlocked(&s)?;
    let existing = vault_networks(&s)?;
    let (mut created, mut updated, mut unchanged, mut unavailable) = (vec![], vec![], vec![], vec![]);
    let now = now_ms();
    for n in nets {
        let (Some(security), Some(password), None) = (n.security, n.password.clone(), n.unavailable) else {
            unavailable.push(json!({ "ssid": n.ssid, "reason": n.unavailable.unwrap_or("agent") }));
            continue;
        };
        let w = WifiNetwork { ssid: n.ssid.clone(), security, password, hidden: n.hidden };
        match existing.iter().find(|(_, i, writable)| *writable && wifi(i).ssid == n.ssid) {
            Some((_, item, _)) if *wifi(item) == w => unchanged.push(n.ssid),
            Some((vault, item, _)) => {
                let mut item = item.clone();
                item.data = ItemData::WifiNetwork(w);
                item.updated_at = now;
                save(&mut s, vault, &item, now)?;
                updated.push(n.ssid);
            }
            None => {
                let id = omapasswd_core::crypto::account::new_id().map_err(internal)?;
                let item = Item::new(id, n.ssid.clone(), ItemData::WifiNetwork(w), now);
                save(&mut s, &p.vault, &item, now)?;
                created.push(n.ssid);
            }
        }
    }
    Ok(json!({ "created": created, "updated": updated, "unchanged": unchanged, "unavailable": unavailable }))
}

fn save(s: &mut Session, vault: &str, item: &Item, now: i64) -> Result<(), MethodError> {
    let acc = s
        .accounts
        .values_mut()
        .find(|a| a.store.vault_ids().iter().any(|v| v == vault))
        .ok_or_else(|| err(codes::NOT_FOUND, "cofre não encontrado"))?;
    if super::sharing::vault_info(acc, vault).0 == Some("read") {
        return Err(err(codes::DENIED, "você só tem permissão de leitura neste cofre"));
    }
    acc.store.save_item(vault, item, now).map_err(internal)
}

#[derive(Deserialize)]
struct ItemRef {
    vault_id: String,
    id: String,
}

#[derive(Deserialize)]
struct RestoreParams {
    items: Vec<ItemRef>,
    /// SSIDs que o usuário confirmou substituir.
    #[serde(default)]
    replace: Vec<String>,
}

/// O que o helper do iwd aceita: os quatro campos e nada mais.
fn helper_profile(w: &WifiNetwork) -> Value {
    let mut p = json!({ "ssid": w.ssid, "hidden": w.hidden, "autoconnect": true });
    if w.security == WifiSecurity::Open {
        p["security"] = json!("open");
    } else {
        p["security"] = json!("psk");
        let is_psk = w.password.len() == 64 && w.password.bytes().all(|b| b.is_ascii_hexdigit());
        p[if is_psk { "psk" } else { "passphrase" }] = json!(w.password);
    }
    p
}

/// `wifi.restore {items: [{vault_id, id}], replace?: [ssid]}`: configura as
/// redes no sistema. Uma rede que já existe com outra senha volta em
/// `conflicts` e só é trocada quando o SSID vier em `replace`.
pub async fn restore(d: &Daemon, p: &Value) -> MethodResult {
    let p: RestoreParams = serde_json::from_value(p.clone()).map_err(|e| err(codes::INVALID_PARAMS, e.to_string()))?;
    let networks: Vec<WifiNetwork> = {
        let s = d.session.lock().await;
        require_unlocked(&s)?;
        let all = vault_networks(&s)?;
        p.items
            .iter()
            .map(|r| {
                all.iter()
                    .find(|(v, i, _)| *v == r.vault_id && i.id == r.id)
                    .map(|(_, i, _)| wifi(i).clone())
                    .ok_or_else(|| err(codes::NOT_FOUND, format!("item {} não encontrado", r.id)))
            })
            .collect::<Result<_, _>>()?
    };
    let backend =
        detect().await.ok_or_else(|| err(codes::UNAVAILABLE, "nenhum gerenciador de rede suportado encontrado"))?;
    let replace: BTreeSet<String> = p.replace.into_iter().collect();
    match backend {
        Backend::Iwd => {
            let input = json!({
                "networks": networks.iter().map(helper_profile).collect::<Vec<_>>(),
                "replace": replace,
            });
            let out = helper("write", Some(input)).await?;
            Ok(json!({
                "written": out["written"], "unchanged": out["unchanged"],
                "conflicts": out["conflicts"], "rejected": out["rejected"],
            }))
        }
        Backend::NetworkManager => nm_restore(networks, &replace).await,
    }
}

fn validate(w: &WifiNetwork) -> Result<(), String> {
    if w.ssid.is_empty() || w.ssid.len() > 32 {
        return Err("o SSID precisa ter de 1 a 32 bytes".into());
    }
    if w.security != WifiSecurity::Open {
        let hex = w.password.len() == 64 && w.password.bytes().all(|b| b.is_ascii_hexdigit());
        if !hex && (w.password.len() < 8 || w.password.len() > 63 || w.password.chars().any(char::is_control)) {
            return Err("a senha WPA precisa ter de 8 a 63 caracteres".into());
        }
    }
    Ok(())
}

async fn nm_restore(networks: Vec<WifiNetwork>, replace: &BTreeSet<String>) -> MethodResult {
    let conn = system_bus().await?;
    let current = nm_list(&conn).await?;
    let (mut written, mut unchanged, mut conflicts, mut rejected) = (vec![], vec![], vec![], vec![]);
    for w in networks {
        if let Err(reason) = validate(&w) {
            rejected.push(json!({ "ssid": w.ssid, "reason": reason }));
            continue;
        }
        let Some(existing) = current.iter().find(|n| n.ssid == w.ssid) else {
            nm_add(&conn, &w).await?;
            written.push(w.ssid);
            continue;
        };
        let same_security = existing.security == Some(w.security);
        let secret = if existing.unavailable.is_none() { nm_secret(&conn, existing).await? } else { None };
        let same_secret = w.security == WifiSecurity::Open || secret.as_deref() == Some(w.password.as_str());
        if same_security && same_secret && existing.hidden == w.hidden {
            unchanged.push(w.ssid);
        } else if !replace.contains(&w.ssid) {
            conflicts.push(w.ssid);
        } else {
            nm_update(&conn, existing.nm_path.as_ref().expect("conexão do NetworkManager"), &w).await?;
            written.push(w.ssid);
        }
    }
    Ok(json!({ "written": written, "unchanged": unchanged, "conflicts": conflicts, "rejected": rejected }))
}

/// O texto do QR de Wi-Fi (`WIFI:T:WPA;S:…;P:…;;`), com `\ ; , : "` escapados.
pub fn qr_text(w: &WifiNetwork) -> String {
    let esc = |s: &str| {
        let mut o = String::new();
        for c in s.chars() {
            if matches!(c, '\\' | ';' | ',' | ':' | '"') {
                o.push('\\');
            }
            o.push(c);
        }
        o
    };
    let mut t = String::from("WIFI:");
    match w.security {
        WifiSecurity::Open => t.push_str("T:nopass;"),
        WifiSecurity::WpaPsk => t.push_str("T:WPA;"),
        // "SAE" ainda não é entendido por todas as câmeras; WPA cobre WPA3 nos celulares atuais.
        WifiSecurity::Sae => t.push_str("T:WPA;R:1;"),
    }
    t.push_str(&format!("S:{};", esc(&w.ssid)));
    if w.security != WifiSecurity::Open {
        t.push_str(&format!("P:{};", esc(&w.password)));
    }
    if w.hidden {
        t.push_str("H:true;");
    }
    t.push(';');
    t
}

/// `wifi.qr {vault_id, id}` → o SVG do QR. A senha não sai do daemon em texto.
pub async fn qr(d: &Daemon, p: &Value) -> MethodResult {
    let r: ItemRef = serde_json::from_value(p.clone()).map_err(|e| err(codes::INVALID_PARAMS, e.to_string()))?;
    let s = d.session.lock().await;
    require_unlocked(&s)?;
    let all = vault_networks(&s)?;
    let (_, item, _) = all
        .iter()
        .find(|(v, i, _)| *v == r.vault_id && i.id == r.id)
        .ok_or_else(|| err(codes::NOT_FOUND, "rede não encontrada"))?;
    let svg = super::qr::encode_svg(&qr_text(wifi(item))).map_err(internal)?;
    Ok(json!({ "svg": svg, "ssid": wifi(item).ssid }))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn net(ssid: &str, security: WifiSecurity, password: &str, hidden: bool) -> WifiNetwork {
        WifiNetwork { ssid: ssid.into(), security, password: password.into(), hidden }
    }

    #[test]
    fn qr_text_escapes_special_characters() {
        assert_eq!(qr_text(&net("Casa", WifiSecurity::WpaPsk, "segredo1", false)), "WIFI:T:WPA;S:Casa;P:segredo1;;");
        assert_eq!(
            qr_text(&net("Café; \"A\"", WifiSecurity::WpaPsk, r"a:b,c\d", true)),
            r#"WIFI:T:WPA;S:Café\; \"A\";P:a\:b\,c\\d;H:true;;"#
        );
        assert_eq!(qr_text(&net("Visitantes", WifiSecurity::Open, "", false)), "WIFI:T:nopass;S:Visitantes;;");
        assert_eq!(qr_text(&net("Nova", WifiSecurity::Sae, "12345678", false)), "WIFI:T:WPA;R:1;S:Nova;P:12345678;;");
    }

    #[test]
    fn qr_code_decodes_back_to_the_network() {
        let text = qr_text(&net("Café da Esquina ☕📶", WifiSecurity::WpaPsk, "senha;com:especiais", true));
        let code = qrcode::QrCode::with_error_correction_level(&text, qrcode::EcLevel::M).unwrap();
        let img = code.render::<image::Luma<u8>>().quiet_zone(true).min_dimensions(256, 256).build();
        let mut prepared = rqrr::PreparedImage::prepare(img);
        let (_, decoded) = prepared.detect_grids()[0].decode().unwrap();
        assert_eq!(decoded, text);
        assert!(super::super::qr::encode_svg(&text).unwrap().contains("<svg"));
    }

    #[test]
    fn helper_profile_has_only_the_allowed_fields() {
        let p = helper_profile(&net("Casa", WifiSecurity::Sae, "12345678", true));
        assert_eq!(
            p,
            json!({ "ssid": "Casa", "security": "psk", "passphrase": "12345678", "hidden": true, "autoconnect": true })
        );
        let hex = "ab".repeat(32);
        assert_eq!(helper_profile(&net("H", WifiSecurity::WpaPsk, &hex, false))["psk"], json!(hex));
        assert_eq!(helper_profile(&net("A", WifiSecurity::Open, "", false)).as_object().unwrap().len(), 4);
    }

    #[test]
    fn uuid_has_version_4_shape() {
        let u = uuid().unwrap();
        assert_eq!(u.len(), 36);
        assert_eq!(&u[14..15], "4");
        assert!("89ab".contains(&u[19..20]));
    }
}
