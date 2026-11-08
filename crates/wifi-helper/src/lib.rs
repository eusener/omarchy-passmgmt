//! Lê e grava perfis Wi-Fi do iwd. Roda como root (via pkexec), então aceita
//! o mínimo: só arquivos `.psk` e `.open` direto no diretório do iwd, com o
//! nome no formato do próprio iwd, e só as chaves `Passphrase`,
//! `PreSharedKey`, `Hidden` e `AutoConnect`. Qualquer outra coisa na entrada
//! faz a rede ser recusada, nunca gravada pela metade.

use std::collections::BTreeSet;
use std::ffi::OsStr;
use std::fs;
use std::io::{self, Read, Write};
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::{DirBuilderExt, MetadataExt, OpenOptionsExt};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

/// Onde o iwd guarda os perfis.
pub const IWD_DIR: &str = "/var/lib/iwd";

/// Tamanho máximo da entrada: algumas centenas de redes cabem com folga.
const MAX_INPUT: u64 = 1 << 20;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Security {
    Open,
    Psk,
}

impl Security {
    fn extension(self) -> &'static str {
        match self {
            Security::Open => "open",
            Security::Psk => "psk",
        }
    }
}

/// Um perfil como entra e sai do helper. Campos desconhecidos recusam a rede.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Profile {
    pub ssid: String,
    pub security: Security,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub passphrase: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub psk: Option<String>,
    #[serde(default)]
    pub hidden: bool,
    #[serde(default = "yes")]
    pub autoconnect: bool,
}

fn yes() -> bool {
    true
}

#[derive(Debug, Default, Serialize, Deserialize)]
pub struct ReadOutput {
    pub networks: Vec<Profile>,
    /// Arquivos que não deu para ler sem perder informação (SSID que não é
    /// UTF-8, por exemplo).
    pub skipped: Vec<String>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WriteInput {
    pub networks: Vec<serde_json::Value>,
    /// SSIDs que o usuário confirmou substituir.
    #[serde(default)]
    pub replace: Vec<String>,
}

#[derive(Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct Rejected {
    pub ssid: String,
    pub reason: String,
}

#[derive(Debug, Default, Serialize, Deserialize)]
pub struct WriteOutput {
    pub written: Vec<String>,
    /// Já estava igual no sistema; nada foi tocado.
    pub unchanged: Vec<String>,
    /// Já existe com outra senha ou outro tipo, e não foi confirmado.
    pub conflicts: Vec<String>,
    pub rejected: Vec<Rejected>,
}

/// O nome de arquivo do iwd para um SSID: direto quando só tem letras e
/// números ASCII, espaço, `-` e `_`; qualquer outro como `=` e o hex dos bytes.
pub fn file_stem(ssid: &str) -> String {
    let plain = ssid.bytes().all(|b| b.is_ascii_alphanumeric() || b"-_ ".contains(&b));
    if plain {
        ssid.to_string()
    } else {
        let mut s = String::from("=");
        for b in ssid.bytes() {
            s.push_str(&format!("{b:02x}"));
        }
        s
    }
}

/// O inverso de [`file_stem`]. `None` para nomes fora do formato.
pub fn ssid_from_stem(stem: &[u8]) -> Option<Result<String, ()>> {
    if let Some(hex) = stem.strip_prefix(b"=") {
        if hex.is_empty() || hex.len() % 2 != 0 || hex.len() > 64 {
            return None;
        }
        let mut bytes = Vec::with_capacity(hex.len() / 2);
        for pair in hex.chunks(2) {
            let s = std::str::from_utf8(pair).ok()?;
            bytes.push(u8::from_str_radix(s, 16).ok()?);
        }
        return Some(String::from_utf8(bytes).map_err(|_| ()));
    }
    if stem.is_empty() || stem.len() > 32 || !stem.iter().all(|b| b.is_ascii_alphanumeric() || b"-_ ".contains(b)) {
        return None;
    }
    Some(Ok(String::from_utf8(stem.to_vec()).expect("ASCII")))
}

/// Confere tudo o que vai para o arquivo.
pub fn validate(p: &Profile) -> Result<(), String> {
    if p.ssid.is_empty() || p.ssid.len() > 32 {
        return Err("o SSID precisa ter de 1 a 32 bytes".into());
    }
    if p.ssid.chars().any(char::is_control) {
        return Err("o SSID tem caracteres de controle".into());
    }
    match p.security {
        Security::Open => {
            if p.passphrase.is_some() || p.psk.is_some() {
                return Err("uma rede aberta não tem senha".into());
            }
        }
        Security::Psk => {
            match (&p.passphrase, &p.psk) {
                (None, None) => return Err("a rede não tem senha".into()),
                (Some(_), Some(_)) => return Err("informe a senha ou a chave pré-compartilhada, não as duas".into()),
                _ => {}
            }
            if let Some(pass) = &p.passphrase
                && (pass.len() < 8 || pass.len() > 63 || pass.chars().any(char::is_control))
            {
                return Err("a senha WPA precisa ter de 8 a 63 caracteres, sem quebras de linha".into());
            }
            if let Some(psk) = &p.psk
                && (psk.len() != 64 || !psk.bytes().all(|b| b.is_ascii_hexdigit()))
            {
                return Err("a chave pré-compartilhada precisa ter 64 dígitos hexadecimais".into());
            }
        }
    }
    Ok(())
}

/// Escapa como o `l_settings` do iwd: barra invertida e espaço inicial.
fn escape(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for (i, c) in value.chars().enumerate() {
        match c {
            '\\' => out.push_str("\\\\"),
            ' ' if i == 0 => out.push_str("\\s"),
            c => out.push(c),
        }
    }
    out
}

fn unescape(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    let mut chars = value.chars();
    while let Some(c) = chars.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match chars.next() {
            Some('s') => out.push(' '),
            Some('n') => out.push('\n'),
            Some('t') => out.push('\t'),
            Some('r') => out.push('\r'),
            Some('\\') => out.push('\\'),
            Some(other) => {
                out.push('\\');
                out.push(other);
            }
            None => out.push('\\'),
        }
    }
    out
}

/// O conteúdo do arquivo, só com as chaves permitidas.
pub fn render(p: &Profile) -> String {
    let mut s = String::new();
    if p.security == Security::Psk {
        s.push_str("[Security]\n");
        if let Some(pass) = &p.passphrase {
            s.push_str(&format!("Passphrase={}\n", escape(pass)));
        }
        if let Some(psk) = &p.psk {
            s.push_str(&format!("PreSharedKey={}\n", psk.to_ascii_lowercase()));
        }
        s.push('\n');
    }
    s.push_str("[Settings]\n");
    s.push_str(&format!("Hidden={}\n", p.hidden));
    s.push_str(&format!("AutoConnect={}\n", p.autoconnect));
    s
}

/// Lê um perfil existente. Do arquivo só interessam as quatro chaves; o
/// resto (IP fixo, chaves derivadas do SAE) é ignorado na leitura.
pub fn parse(ssid: String, security: Security, text: &str) -> Profile {
    let mut p = Profile { ssid, security, passphrase: None, psk: None, hidden: false, autoconnect: true };
    let mut section = String::new();
    for line in text.lines() {
        let line = line.trim_start();
        if line.starts_with('#') || line.is_empty() {
            continue;
        }
        if let Some(name) = line.strip_prefix('[').and_then(|l| l.strip_suffix(']')) {
            section = name.to_string();
            continue;
        }
        let Some((key, value)) = line.split_once('=') else { continue };
        let (key, value) = (key.trim(), unescape(value));
        match (section.as_str(), key) {
            ("Security", "Passphrase") if security == Security::Psk => p.passphrase = Some(value),
            ("Security", "PreSharedKey") if security == Security::Psk => p.psk = Some(value.to_ascii_lowercase()),
            ("Settings", "Hidden") => p.hidden = value.trim() == "true",
            ("Settings", "AutoConnect") => p.autoconnect = value.trim() != "false",
            _ => {}
        }
    }
    // Com a senha, a chave derivada é redundante.
    if p.passphrase.is_some() {
        p.psk = None;
    }
    p
}

/// O diretório precisa ser um diretório de verdade, não um link, do root.
fn check_dir(dir: &Path, expect_root: bool) -> io::Result<()> {
    let meta = fs::symlink_metadata(dir)?;
    if !meta.file_type().is_dir() {
        return Err(io::Error::other(format!("{} não é um diretório", dir.display())));
    }
    if expect_root && meta.uid() != 0 {
        return Err(io::Error::other(format!("{} não pertence ao root", dir.display())));
    }
    Ok(())
}

fn read_regular(path: &Path) -> io::Result<String> {
    let mut f = fs::OpenOptions::new().read(true).custom_flags(libc::O_NOFOLLOW).open(path)?;
    if !f.metadata()?.file_type().is_file() {
        return Err(io::Error::other("não é um arquivo comum"));
    }
    let mut s = String::new();
    Read::by_ref(&mut f).take(MAX_INPUT).read_to_string(&mut s)?;
    Ok(s)
}

/// Todos os perfis `.psk` e `.open` do diretório.
pub fn read_all(dir: &Path, expect_root: bool) -> io::Result<ReadOutput> {
    let mut out = ReadOutput::default();
    match check_dir(dir, expect_root) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(out),
        r => r?,
    }
    let mut entries: Vec<_> = fs::read_dir(dir)?.filter_map(Result::ok).collect();
    entries.sort_by_key(|e| e.file_name());
    for entry in entries {
        let name = entry.file_name();
        let path = Path::new(&name);
        let security = match path.extension().map(OsStr::as_bytes) {
            Some(b"psk") => Security::Psk,
            Some(b"open") => Security::Open,
            _ => continue,
        };
        let Some(stem) = path.file_stem() else { continue };
        let ssid = match ssid_from_stem(stem.as_bytes()) {
            Some(Ok(s)) => s,
            Some(Err(())) | None => {
                out.skipped.push(name.to_string_lossy().into_owned());
                continue;
            }
        };
        match read_regular(&entry.path()) {
            Ok(text) => out.networks.push(parse(ssid, security, &text)),
            Err(_) => out.skipped.push(name.to_string_lossy().into_owned()),
        }
    }
    Ok(out)
}

fn target(dir: &Path, ssid: &str, security: Security) -> PathBuf {
    dir.join(format!("{}.{}", file_stem(ssid), security.extension()))
}

/// Grava de forma atômica: arquivo novo exclusivo (sem seguir links) e rename.
fn write_atomic(dir: &Path, dest: &Path, content: &str) -> io::Result<()> {
    let tmp = dir.join(format!(".omapasswd-{}.tmp", std::process::id()));
    let _ = fs::remove_file(&tmp);
    let mut f =
        fs::OpenOptions::new().write(true).create_new(true).mode(0o600).custom_flags(libc::O_NOFOLLOW).open(&tmp)?;
    let result = f.write_all(content.as_bytes()).and_then(|_| f.sync_all()).and_then(|_| fs::rename(&tmp, dest));
    if result.is_err() {
        let _ = fs::remove_file(&tmp);
    }
    result
}

/// Grava as redes pedidas. Uma rede que já existe com outra senha ou outro
/// tipo só é substituída se o SSID estiver em `replace`.
pub fn write_all(dir: &Path, input: WriteInput, expect_root: bool) -> io::Result<WriteOutput> {
    let mut out = WriteOutput::default();
    match check_dir(dir, expect_root) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => {
            fs::DirBuilder::new().mode(0o700).create(dir)?;
        }
        r => r?,
    }
    let replace: BTreeSet<String> = input.replace.into_iter().collect();
    let existing = read_all(dir, expect_root)?;
    let mut seen = BTreeSet::new();
    for raw in input.networks {
        let ssid_hint = raw.get("ssid").and_then(|s| s.as_str()).unwrap_or("").to_string();
        let profile: Profile = match serde_json::from_value(raw) {
            Ok(p) => p,
            Err(e) => {
                out.rejected.push(Rejected { ssid: ssid_hint, reason: format!("campos inválidos: {e}") });
                continue;
            }
        };
        if let Err(reason) = validate(&profile) {
            out.rejected.push(Rejected { ssid: profile.ssid, reason });
            continue;
        }
        if !seen.insert(profile.ssid.clone()) {
            out.rejected.push(Rejected { ssid: profile.ssid, reason: "rede repetida no pedido".into() });
            continue;
        }
        let current: Vec<&Profile> = existing.networks.iter().filter(|n| n.ssid == profile.ssid).collect();
        let same_secret = |c: &Profile| {
            c.security == profile.security
                && c.passphrase == profile.passphrase
                && c.psk == profile.psk.as_ref().map(|k| k.to_ascii_lowercase())
        };
        if !current.is_empty() && current.iter().all(|c| same_secret(c)) {
            out.unchanged.push(profile.ssid);
            continue;
        }
        if !current.is_empty() && !replace.contains(&profile.ssid) {
            out.conflicts.push(profile.ssid);
            continue;
        }
        let dest = target(dir, &profile.ssid, profile.security);
        write_atomic(dir, &dest, &render(&profile))?;
        // Uma rede que mudou de aberta para protegida (ou o contrário) não
        // pode ficar com os dois perfis.
        for c in current {
            if c.security != profile.security {
                let _ = fs::remove_file(target(dir, &c.ssid, c.security));
            }
        }
        out.written.push(profile.ssid);
    }
    Ok(out)
}

/// Lê a entrada de `write` com limite de tamanho.
pub fn read_input(r: impl Read) -> Result<WriteInput, String> {
    let mut buf = Vec::new();
    r.take(MAX_INPUT + 1).read_to_end(&mut buf).map_err(|e| e.to_string())?;
    if buf.len() as u64 > MAX_INPUT {
        return Err("entrada grande demais".into());
    }
    serde_json::from_slice(&buf).map_err(|e| format!("entrada inválida: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn psk(ssid: &str, pass: &str) -> Profile {
        Profile {
            ssid: ssid.into(),
            security: Security::Psk,
            passphrase: Some(pass.into()),
            psk: None,
            hidden: false,
            autoconnect: true,
        }
    }

    fn write(dir: &Path, networks: Vec<serde_json::Value>, replace: &[&str]) -> WriteOutput {
        let input = WriteInput { networks, replace: replace.iter().map(|s| s.to_string()).collect() };
        write_all(dir, input, false).unwrap()
    }

    #[test]
    fn file_names_follow_iwd() {
        assert_eq!(file_stem("Casa_5G-2 x"), "Casa_5G-2 x");
        assert_eq!(file_stem("HOME@NET"), "=484f4d45404e4554");
        assert_eq!(file_stem("../etc/passwd"), "=2e2e2f6574632f706173737764");
        for ssid in ["Café ☕ 📶", "../../x", "a/b", "HOME@NET_5G", "plain"] {
            assert_eq!(ssid_from_stem(file_stem(ssid).as_bytes()), Some(Ok(ssid.to_string())));
        }
        assert_eq!(ssid_from_stem(b"../x"), None);
        assert_eq!(ssid_from_stem(b"=zz"), None);
        assert_eq!(ssid_from_stem(b"=ff"), Some(Err(())));
    }

    #[test]
    fn round_trip_with_accents_emoji_and_escapes() {
        let dir = tempfile::tempdir().unwrap();
        let nets = vec![
            psk("Café da Esquina ☕📶", " senha com\\barra"),
            Profile { hidden: true, autoconnect: false, ..psk("Oculta", "12345678") },
            Profile {
                ssid: "Aberta".into(),
                security: Security::Open,
                passphrase: None,
                psk: None,
                hidden: false,
                autoconnect: true,
            },
            Profile {
                ssid: "Hex".into(),
                security: Security::Psk,
                passphrase: None,
                psk: Some("AB".repeat(32)),
                hidden: false,
                autoconnect: true,
            },
        ];
        let out = write(dir.path(), nets.iter().map(|n| serde_json::to_value(n).unwrap()).collect(), &[]);
        assert_eq!(out.written.len(), 4, "{out:?}");
        let text = fs::read_to_string(dir.path().join(format!("{}.psk", file_stem("Café da Esquina ☕📶")))).unwrap();
        assert!(text.contains("Passphrase=\\ssenha com\\\\barra\n"), "{text}");
        let back = read_all(dir.path(), false).unwrap();
        let mut expected = nets.clone();
        expected[3].psk = Some("ab".repeat(32));
        for n in &expected {
            assert!(back.networks.contains(n), "{n:?} ∉ {:?}", back.networks);
        }
        let mode = fs::metadata(dir.path().join("Oculta.psk")).unwrap().mode() & 0o777;
        assert_eq!(mode, 0o600);
    }

    #[test]
    fn dot_dot_ssid_stays_inside_the_directory() {
        let dir = tempfile::tempdir().unwrap();
        let inner = dir.path().join("iwd");
        let out = write(&inner, vec![json!({"ssid": "../fora", "security": "psk", "passphrase": "12345678"})], &[]);
        assert_eq!(out.written, ["../fora"]);
        let names: Vec<_> = fs::read_dir(&inner).unwrap().map(|e| e.unwrap().file_name()).collect();
        assert_eq!(names, [OsStr::new("=2e2e2f666f7261.psk")]);
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1, "nada fora do diretório");
    }

    #[test]
    fn extra_fields_and_bad_values_are_rejected() {
        let dir = tempfile::tempdir().unwrap();
        let out = write(
            dir.path(),
            vec![
                json!({"ssid": "Extra", "security": "psk", "passphrase": "12345678", "ipv4": {"Address": "10.0.0.2"}}),
                json!({"ssid": "Caminho", "security": "psk", "passphrase": "12345678", "path": "/etc/shadow"}),
                json!({"ssid": "Quebra", "security": "psk", "passphrase": "1234\n[IPv4]\nAddress=1"}),
                json!({"ssid": "Curta", "security": "psk", "passphrase": "123"}),
                json!({"ssid": "Aberta", "security": "open", "passphrase": "12345678"}),
                json!({"ssid": "Tipo", "security": "8021x", "passphrase": "12345678"}),
                json!({"ssid": "", "security": "open"}),
                json!({"ssid": "x".repeat(33), "security": "open"}),
                json!({"ssid": "PSK", "security": "psk", "psk": "zz"}),
            ],
            &[],
        );
        assert!(out.written.is_empty(), "{out:?}");
        assert_eq!(out.rejected.len(), 9);
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 0);
    }

    #[test]
    fn unknown_top_level_fields_refuse_the_request() {
        assert!(read_input(&br#"{"networks": [], "command": "rm"}"#[..]).is_err());
        assert!(read_input(&br#"{"networks": []}"#[..]).is_ok());
    }

    #[test]
    fn existing_networks_need_confirmation() {
        let dir = tempfile::tempdir().unwrap();
        let v = |p: &Profile| serde_json::to_value(p).unwrap();
        write(dir.path(), vec![v(&psk("Casa", "senha-antiga"))], &[]);
        // Igual: não toca.
        let out = write(dir.path(), vec![v(&psk("Casa", "senha-antiga"))], &[]);
        assert_eq!(out.unchanged, ["Casa"]);
        // Outra senha: conflito até confirmar.
        let out = write(dir.path(), vec![v(&psk("Casa", "senha-nova!"))], &[]);
        assert_eq!(out.conflicts, ["Casa"]);
        assert!(fs::read_to_string(dir.path().join("Casa.psk")).unwrap().contains("senha-antiga"));
        let out = write(dir.path(), vec![v(&psk("Casa", "senha-nova!"))], &["Casa"]);
        assert_eq!(out.written, ["Casa"]);
        assert!(fs::read_to_string(dir.path().join("Casa.psk")).unwrap().contains("senha-nova!"));
        // Virou aberta: o perfil antigo some.
        let open = Profile {
            ssid: "Casa".into(),
            security: Security::Open,
            passphrase: None,
            psk: None,
            hidden: false,
            autoconnect: true,
        };
        assert_eq!(write(dir.path(), vec![v(&open)], &[]).conflicts, ["Casa"]);
        assert_eq!(write(dir.path(), vec![v(&open)], &["Casa"]).written, ["Casa"]);
        assert!(!dir.path().join("Casa.psk").exists());
        assert!(dir.path().join("Casa.open").exists());
    }

    #[test]
    fn reading_ignores_other_files_and_keys() {
        let dir = tempfile::tempdir().unwrap();
        fs::write(dir.path().join("Corp.8021x"), "[Security]\nEAP-Method=PEAP\n").unwrap();
        fs::write(dir.path().join("notas.txt"), "x").unwrap();
        fs::write(dir.path().join("=ff.psk"), "[Security]\nPassphrase=12345678\n").unwrap();
        fs::write(
            dir.path().join("Casa.psk"),
            "[Security]\nPassphrase=12345678\nPreSharedKey=00\nSAE-PT-Group19=aa\n\n[IPv4]\nAddress=10.0.0.2\n",
        )
        .unwrap();
        std::os::unix::fs::symlink("/etc/passwd", dir.path().join("Link.psk")).unwrap();
        let out = read_all(dir.path(), false).unwrap();
        assert_eq!(out.networks, [psk("Casa", "12345678")]);
        assert_eq!(out.skipped, ["=ff.psk", "Link.psk"]);
    }
}
