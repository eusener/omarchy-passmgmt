//! Comandos de terminal. Todos falam com o daemon pelo socket, com o papel
//! `cli`; a primeira vez que um terminal pede segredos, a GUI pede aprovação.
//!
//! Saída: texto legível por padrão, JSON com `--json`. Código de saída 0 em
//! sucesso e 1 em erro, com o erro na saída de erro.

use std::collections::HashMap;
use std::io::{IsTerminal, Read, Write};

use clap::{Args, Parser, Subcommand};
use omapasswd_proto::ipc::{Role, codes};
use serde_json::{Value, json};

use crate::client::{Client, ClientError};
use crate::paths;

#[derive(Parser)]
#[command(name = "omapasswd", version, about = "Gerenciador de senhas do Omarchy")]
pub struct Cli {
    #[command(subcommand)]
    pub command: Command,
}

#[derive(Args, Clone, Copy)]
pub struct Output {
    /// Saída em JSON.
    #[arg(long, global = true)]
    pub json: bool,
}

#[derive(Subcommand)]
pub enum Command {
    /// Roda o daemon local (normalmente iniciado pelo systemd).
    Daemon,
    /// Host de native messaging da extensão (executado pelo navegador).
    #[command(hide = true)]
    NativeHost {
        /// O navegador passa a origem da extensão (e o Firefox, o caminho do manifest).
        #[arg(trailing_var_arg = true, allow_hyphen_values = true)]
        args: Vec<String>,
    },
    /// Estado do cofre e do daemon.
    Status(Output),
    /// Trava o cofre (todas as contas, ou uma).
    Lock {
        #[arg(long)]
        account: Option<String>,
    },
    /// Destrava o cofre.
    Unlock,
    /// Sincroniza com o servidor.
    Sync(Output),
    /// Contas deste dispositivo.
    #[command(subcommand)]
    Account(AccountCommand),
    /// Lista os cofres.
    Vaults(Output),
    /// Lista os itens (sem segredos).
    List {
        #[arg(long)]
        vault: Option<String>,
        #[command(flatten)]
        out: Output,
    },
    /// Busca itens por título, usuário, URL, tags e notas.
    Search {
        query: String,
        #[command(flatten)]
        out: Output,
    },
    /// Mostra um item (segredos ocultos, a não ser com --reveal).
    Get {
        item: String,
        #[arg(long)]
        vault: Option<String>,
        #[arg(long)]
        reveal: bool,
        #[command(flatten)]
        out: Output,
    },
    /// Imprime o valor de uma referência opw://cofre/item/campo.
    Read { reference: String },
    /// Código 2FA atual de um item.
    Totp {
        item: String,
        #[arg(long)]
        vault: Option<String>,
        #[command(flatten)]
        out: Output,
    },
    /// Cria um item.
    #[command(subcommand)]
    Create(CreateCommand),
    /// Altera um item.
    Edit(EditArgs),
    /// Manda um item para a lixeira.
    Delete {
        item: String,
        #[arg(long)]
        vault: Option<String>,
    },
    /// Gera uma senha, frase-senha ou PIN.
    Generate {
        #[arg(long, default_value_t = 20)]
        length: usize,
        #[arg(long)]
        no_symbols: bool,
        /// Frase-senha com N palavras.
        #[arg(long)]
        words: Option<usize>,
        /// PIN com N dígitos.
        #[arg(long)]
        pin: Option<usize>,
    },
    /// Executa um comando com segredos resolvidos em variáveis de ambiente.
    Run(RunArgs),
    /// Instala a skill para agentes de código.
    #[command(subcommand)]
    Skill(SkillCommand),
    /// Agente SSH.
    #[command(subcommand)]
    Ssh(SshCommand),
    /// Backups `.opwbackup`, sem servidor nem daemon.
    #[command(subcommand)]
    Backup(BackupCommand),
    /// Abre a janela principal.
    Open,
    /// Abre a busca flutuante (para um atalho global do Hyprland).
    Quick,
}

#[derive(Subcommand)]
pub enum AccountCommand {
    /// Lista as contas.
    List(Output),
    /// Escolhe a conta que os comandos usam (sem argumento, volta a usar todas).
    Switch { email: Option<String> },
    /// Entra numa conta neste dispositivo (primeiro acesso).
    Add {
        #[arg(long)]
        server: String,
        #[arg(long)]
        email: String,
    },
}

#[derive(Subcommand)]
pub enum CreateCommand {
    /// Um login.
    Login {
        #[arg(long)]
        title: String,
        #[arg(long)]
        username: Option<String>,
        #[arg(long)]
        url: Option<String>,
        #[arg(long)]
        vault: Option<String>,
        #[arg(long)]
        notes: Option<String>,
        /// Gera uma senha forte para o item.
        #[arg(long, conflicts_with = "password_stdin")]
        generate_password: bool,
        /// Lê a senha da entrada padrão.
        #[arg(long)]
        password_stdin: bool,
    },
    /// Uma nota segura (texto lido da entrada padrão).
    Note {
        #[arg(long)]
        title: String,
        #[arg(long)]
        vault: Option<String>,
    },
}

#[derive(Args)]
pub struct EditArgs {
    item: String,
    #[arg(long)]
    vault: Option<String>,
    #[arg(long)]
    title: Option<String>,
    #[arg(long)]
    username: Option<String>,
    #[arg(long)]
    url: Option<String>,
    #[arg(long)]
    notes: Option<String>,
    #[arg(long, conflicts_with = "password_stdin")]
    generate_password: bool,
    #[arg(long)]
    password_stdin: bool,
    /// Lê da entrada padrão uma URI otpauth:// ou um segredo 2FA.
    #[arg(long)]
    totp_stdin: bool,
}

#[derive(Args)]
pub struct RunArgs {
    /// Arquivo .env com valores ou referências opw://.
    #[arg(long = "env-file")]
    env_files: Vec<String>,
    /// NOME=valor ou NOME=opw://…
    #[arg(long = "env")]
    envs: Vec<String>,
    /// Não esconde os segredos na saída do comando.
    #[arg(long)]
    no_masking: bool,
    #[arg(last = true, required = true)]
    command: Vec<String>,
}

#[derive(Subcommand)]
pub enum BackupCommand {
    /// Decifra um backup num JSON em claro: pede a senha do backup ou, num
    /// backup automático, a senha mestra e a Secret Key do Emergency Kit.
    Decrypt {
        file: std::path::PathBuf,
        /// Onde gravar o JSON (modo 0600).
        #[arg(long)]
        out: std::path::PathBuf,
    },
}

#[derive(Subcommand)]
pub enum SshCommand {
    /// Mostra a configuração do cliente SSH e, com confirmação, a acrescenta ao ~/.ssh/config.
    Setup {
        /// Acrescenta sem perguntar.
        #[arg(long)]
        yes: bool,
    },
}

/// Marca do trecho que `ssh setup` acrescenta ao `~/.ssh/config`.
const SSH_MARKER: &str = "# omapasswd: agente SSH";

/// O trecho de configuração do cliente SSH para o socket do agente.
pub fn ssh_config_snippet() -> String {
    // Com XDG_RUNTIME_DIR, o caminho fica independente do UID.
    let agent = if std::env::var_os("XDG_RUNTIME_DIR").is_some() {
        "${XDG_RUNTIME_DIR}/omapasswd/ssh-agent.sock".to_owned()
    } else {
        crate::paths::ssh_agent_socket().display().to_string()
    };
    format!("{SSH_MARKER}\nHost *\n    IdentityAgent \"{agent}\"\n")
}

/// Acrescenta o trecho ao arquivo, uma vez só, de forma atômica e com modo 0600.
pub fn append_ssh_config(path: &std::path::Path) -> std::io::Result<bool> {
    use std::io::Write;
    use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
    let current = std::fs::read_to_string(path).unwrap_or_default();
    if current.contains(SSH_MARKER) {
        return Ok(false);
    }
    let dir = path.parent().expect("arquivo dentro de um diretório");
    if !dir.exists() {
        std::fs::create_dir_all(dir)?;
        std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o700))?;
    }
    let mode = std::fs::metadata(path).map(|m| m.permissions().mode() & 0o777).unwrap_or(0o600);
    let mut next = current.clone();
    if !next.is_empty() && !next.ends_with('\n') {
        next.push('\n');
    }
    if !next.is_empty() {
        next.push('\n');
    }
    next.push_str(&ssh_config_snippet());
    let tmp = path.with_extension("omapasswd-tmp");
    let mut f = std::fs::OpenOptions::new().write(true).create(true).truncate(true).mode(mode).open(&tmp)?;
    f.write_all(next.as_bytes())?;
    f.sync_all()?;
    std::fs::rename(&tmp, path)?;
    Ok(true)
}

#[derive(Subcommand)]
pub enum SkillCommand {
    /// Grava a skill no diretório de skills do usuário.
    Install {
        #[arg(long)]
        dir: Option<std::path::PathBuf>,
    },
}

/// A skill embutida no binário.
pub const SKILL: &str = include_str!("../assets/SKILL.md");

/// Erro de um comando: mensagem para a saída de erro, código 1.
#[derive(Debug)]
pub struct CliError(pub String);

impl From<ClientError> for CliError {
    fn from(e: ClientError) -> Self {
        CliError(e.to_string())
    }
}

type R<T> = Result<T, CliError>;

async fn connect() -> R<Client> {
    let socket = paths::daemon_socket();
    Client::connect(&socket, Role::Cli, "terminal").await.map_err(|e| match e {
        ClientError::Io(_) => CliError(format!(
            "o daemon do omapasswd não está rodando ({}).\nInicie com: systemctl --user start omapasswd.socket",
            socket.display()
        )),
        other => other.into(),
    })
}

/// Chama um método; se o cofre estiver travado, destrava (pela GUI, pelo
/// terminal ou falha, conforme o ambiente) e tenta de novo.
async fn call(c: &mut Client, method: &str, mut params: Value) -> R<Value> {
    if let (Some(obj), Some(account)) = (params.as_object_mut(), selected_account()) {
        obj.entry("account").or_insert(json!(account));
    }
    match c.call(method, params.clone()).await {
        Err(ClientError::Rpc(e)) if e.code == codes::LOCKED => {
            unlock_interactive(c).await?;
            Ok(c.call(method, params).await?)
        }
        other => Ok(other?),
    }
}

async fn unlock_interactive(c: &mut Client) -> R<()> {
    if std::io::stdin().is_terminal() {
        let pw = rpassword::prompt_password("Senha mestra: ").map_err(|e| CliError(e.to_string()))?;
        c.call("unlock", json!({ "password": pw })).await?;
        return Ok(());
    }
    if std::env::var_os("WAYLAND_DISPLAY").is_some() {
        c.call("unlock.prompt", json!({})).await?;
        return Ok(());
    }
    Err(CliError("cofre travado: destrave no app ou rode `omapasswd unlock` num terminal".into()))
}

fn selected_account_file() -> std::path::PathBuf {
    paths::data_dir().join("cli-account")
}

/// A conta escolhida com `omapasswd account switch`, se houver.
fn selected_account() -> Option<String> {
    std::fs::read_to_string(selected_account_file()).ok().map(|s| s.trim().to_owned()).filter(|s| !s.is_empty())
}

fn print(out: Output, value: &Value, human: impl FnOnce(&Value) -> String) {
    if out.json {
        println!("{}", serde_json::to_string_pretty(value).expect("serializa"));
    } else {
        let text = human(value);
        if !text.is_empty() {
            println!("{text}");
        }
    }
}

fn read_stdin_secret(what: &str) -> R<String> {
    if std::io::stdin().is_terminal() {
        return rpassword::prompt_password(format!("{what}: ")).map_err(|e| CliError(e.to_string()));
    }
    let mut s = String::new();
    std::io::stdin().read_to_string(&mut s).map_err(|e| CliError(e.to_string()))?;
    Ok(s.trim_end_matches(['\n', '\r']).to_owned())
}

fn table(items: &Value) -> String {
    items
        .as_array()
        .map(|a| {
            a.iter()
                .map(|i| {
                    format!(
                        "{:<32}  {:<12}  {}",
                        i["title"].as_str().unwrap_or(""),
                        i["vault"].as_str().unwrap_or(""),
                        i["username"].as_str().unwrap_or("")
                    )
                })
                .collect::<Vec<_>>()
                .join("\n")
        })
        .unwrap_or_default()
}

/// Lê um .env: `NOME=valor`, linhas vazias e `#` ignoradas, aspas removidas.
pub fn parse_env_file(text: &str) -> Vec<(String, String)> {
    text.lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .filter_map(|l| {
            let l = l.strip_prefix("export ").unwrap_or(l);
            let (k, v) = l.split_once('=')?;
            let v = v.trim();
            let v = v
                .strip_prefix('"')
                .and_then(|x| x.strip_suffix('"'))
                .or_else(|| v.strip_prefix('\'').and_then(|x| x.strip_suffix('\'')))
                .unwrap_or(v);
            Some((k.trim().to_owned(), v.to_owned()))
        })
        .collect()
}

/// Troca cada segredo por `<oculto>`.
pub fn mask(text: &str, secrets: &[String]) -> String {
    let mut out = text.to_owned();
    for s in secrets.iter().filter(|s| s.len() >= 4) {
        out = out.replace(s.as_str(), "<oculto>");
    }
    out
}

async fn run(args: RunArgs) -> R<i32> {
    let mut vars: Vec<(String, String)> = Vec::new();
    for f in &args.env_files {
        let text = std::fs::read_to_string(f).map_err(|e| CliError(format!("{f}: {e}")))?;
        vars.extend(parse_env_file(&text));
    }
    for e in &args.envs {
        let (k, v) = e.split_once('=').ok_or_else(|| CliError(format!("--env espera NOME=valor: {e}")))?;
        vars.push((k.to_owned(), v.to_owned()));
    }
    // Variáveis já exportadas com referências também são resolvidas.
    for (k, v) in std::env::vars() {
        if omapasswd_core::vault::reference::Reference::is_reference(&v) && !vars.iter().any(|(n, _)| *n == k) {
            vars.push((k, v));
        }
    }
    let mut resolved: HashMap<String, String> = HashMap::new();
    let mut secrets = Vec::new();
    let needs_daemon = vars.iter().any(|(_, v)| omapasswd_core::vault::reference::Reference::is_reference(v));
    let mut client = if needs_daemon { Some(connect().await?) } else { None };
    for (k, v) in vars {
        let value = if omapasswd_core::vault::reference::Reference::is_reference(&v) {
            let c = client.as_mut().expect("conectado");
            let s = call(c, "resolve", json!({ "reference": v })).await?.as_str().unwrap_or_default().to_owned();
            secrets.push(s.clone());
            s
        } else {
            v
        };
        resolved.insert(k, value);
    }
    let mut cmd = std::process::Command::new(&args.command[0]);
    cmd.args(&args.command[1..]).envs(&resolved);
    if args.no_masking {
        let status = cmd.status().map_err(|e| CliError(format!("{}: {e}", args.command[0])))?;
        return Ok(status.code().unwrap_or(1));
    }
    cmd.stdout(std::process::Stdio::piped()).stderr(std::process::Stdio::piped());
    let mut child = cmd.spawn().map_err(|e| CliError(format!("{}: {e}", args.command[0])))?;
    let mut stdout = child.stdout.take().expect("pipe");
    let mut stderr = child.stderr.take().expect("pipe");
    let s2 = secrets.clone();
    let err_thread = std::thread::spawn(move || copy_masked(&mut stderr, &mut std::io::stderr(), &s2));
    copy_masked(&mut stdout, &mut std::io::stdout(), &secrets);
    let _ = err_thread.join();
    let status = child.wait().map_err(|e| CliError(e.to_string()))?;
    Ok(status.code().unwrap_or(1))
}

/// Copia linha a linha, escondendo os segredos (um segredo não atravessa linhas).
fn copy_masked(from: &mut impl Read, to: &mut impl Write, secrets: &[String]) {
    let mut reader = std::io::BufReader::new(from);
    let mut line = Vec::new();
    loop {
        line.clear();
        match std::io::BufRead::read_until(&mut reader, b'\n', &mut line) {
            Ok(0) | Err(_) => break,
            Ok(_) => {
                let text = String::from_utf8_lossy(&line);
                let _ = to.write_all(mask(&text, secrets).as_bytes());
                let _ = to.flush();
            }
        }
    }
}

/// Executa um comando do terminal. Devolve o código de saída.
pub async fn execute(command: Command) -> R<i32> {
    match command {
        Command::Daemon | Command::NativeHost { .. } => unreachable!("tratado no main"),
        Command::Status(out) => {
            let mut c = connect().await?;
            let v = c.call("status", json!(null)).await?;
            print(out, &v, |v| {
                format!(
                    "cofre: {}\ncontas: {}",
                    if v["locked"] == json!(true) { "travado" } else { "destravado" },
                    v["accounts"]
                )
            });
        }
        Command::Lock { account } => {
            let mut c = connect().await?;
            c.call("lock", json!({ "account_id": account })).await?;
        }
        Command::Unlock => {
            let mut c = connect().await?;
            if !std::io::stdin().is_terminal() && std::env::var_os("WAYLAND_DISPLAY").is_none() {
                return Err(CliError("cofre travado e sem terminal nem sessão gráfica para pedir a senha".into()));
            }
            unlock_interactive(&mut c).await?;
        }
        Command::Sync(out) => {
            let mut c = connect().await?;
            let v = call(&mut c, "sync", json!(null)).await?;
            print(out, &v, |v| format!("sincronizado: {}", v));
        }
        Command::Account(AccountCommand::List(out)) => {
            let mut c = connect().await?;
            let v = c.call("accounts", json!(null)).await?;
            print(out, &v, |v| {
                v.as_array()
                    .map(|a| {
                        a.iter()
                            .map(|x| {
                                format!(
                                    "{}  {}  {}",
                                    x["email"].as_str().unwrap_or(""),
                                    x["server_url"].as_str().unwrap_or(""),
                                    if x["unlocked"] == json!(true) { "destravada" } else { "travada" }
                                )
                            })
                            .collect::<Vec<_>>()
                            .join("\n")
                    })
                    .unwrap_or_default()
            });
        }
        Command::Account(AccountCommand::Switch { email }) => {
            let file = selected_account_file();
            match email {
                Some(e) => {
                    let mut c = connect().await?;
                    let accounts = c.call("accounts", json!(null)).await?;
                    if !accounts
                        .as_array()
                        .is_some_and(|a| a.iter().any(|x| x["email"] == json!(e) || x["account_id"] == json!(e)))
                    {
                        return Err(CliError(format!("conta não configurada neste dispositivo: {e}")));
                    }
                    std::fs::create_dir_all(file.parent().expect("dentro do diretório de dados"))
                        .map_err(|e| CliError(e.to_string()))?;
                    std::fs::write(&file, &e).map_err(|e| CliError(e.to_string()))?;
                    eprintln!("Comandos usarão a conta {e}.");
                }
                None => {
                    let _ = std::fs::remove_file(&file);
                    eprintln!("Comandos usarão todas as contas destravadas.");
                }
            }
        }
        Command::Account(AccountCommand::Add { server, email }) => {
            let mut c = connect().await?;
            let password = rpassword::prompt_password("Senha mestra: ").map_err(|e| CliError(e.to_string()))?;
            let secret_key = rpassword::prompt_password("Secret Key (OP1-…): ").map_err(|e| CliError(e.to_string()))?;
            let base = json!({ "server_url": server, "email": email, "password": password, "secret_key": secret_key });
            let first = c.call("account.add", base.clone()).await?;
            if first["needs_confirmation"] == json!(true) {
                let fp = first["fingerprint"].as_str().unwrap_or_default();
                eprint!(
                    "Impressão digital do servidor:\n  {fp}\nConfira com `omapasswd-server admin identity show`. Confirma? [s/N] "
                );
                let mut answer = String::new();
                std::io::stdin().read_line(&mut answer).map_err(|e| CliError(e.to_string()))?;
                if !matches!(answer.trim().to_lowercase().as_str(), "s" | "sim" | "y" | "yes") {
                    return Err(CliError("cancelado".into()));
                }
                let mut p = base;
                p["fingerprint"] = json!(fp);
                c.call("account.add", p).await?;
            }
            eprintln!("Conta adicionada.");
        }
        Command::Vaults(out) => {
            let mut c = connect().await?;
            let v = call(&mut c, "vaults", json!(null)).await?;
            print(out, &v, |v| {
                v.as_array()
                    .map(|a| {
                        a.iter()
                            .map(|x| {
                                format!(
                                    "{}  {}",
                                    x["name"].as_str().unwrap_or(""),
                                    x["vault_id"].as_str().unwrap_or("")
                                )
                            })
                            .collect::<Vec<_>>()
                            .join("\n")
                    })
                    .unwrap_or_default()
            });
        }
        Command::List { vault, out } => {
            let mut c = connect().await?;
            let v = call(&mut c, "list", json!({ "vault": vault })).await?;
            print(out, &v, table);
        }
        Command::Search { query, out } => {
            let mut c = connect().await?;
            let v = call(&mut c, "search", json!({ "query": query })).await?;
            print(out, &v, table);
        }
        Command::Get { item, vault, reveal, out } => {
            let mut c = connect().await?;
            let v = call(&mut c, "get", json!({ "item": item, "vault": vault, "reveal": reveal })).await?;
            print(out, &v, |v| serde_json::to_string_pretty(&v["item"]).unwrap_or_default());
        }
        Command::Read { reference } => {
            let mut c = connect().await?;
            let v = call(&mut c, "read", json!({ "reference": reference })).await?;
            // Sem quebra de linha: pronto para $(omapasswd read …).
            print!("{}", v.as_str().unwrap_or_default());
            let _ = std::io::stdout().flush();
        }
        Command::Totp { item, vault, out } => {
            let mut c = connect().await?;
            let v = call(&mut c, "totp", json!({ "item": item, "vault": vault })).await?;
            print(out, &v, |v| v["code"].as_str().unwrap_or_default().to_owned());
        }
        Command::Create(CreateCommand::Login {
            title,
            username,
            url,
            vault,
            notes,
            generate_password,
            password_stdin,
        }) => {
            let mut c = connect().await?;
            let password = if generate_password {
                Some(c.call("generate", json!({ "kind": "password" })).await?.as_str().unwrap_or_default().to_owned())
            } else if password_stdin {
                Some(read_stdin_secret("Senha")?)
            } else {
                None
            };
            let v = call(
                &mut c,
                "create",
                json!({ "kind": "login", "vault": vault, "title": title, "username": username, "url": url, "notes": notes, "password": password }),
            )
            .await?;
            println!("{}", v["id"].as_str().unwrap_or_default());
        }
        Command::Create(CreateCommand::Note { title, vault }) => {
            let mut c = connect().await?;
            let mut notes = String::new();
            std::io::stdin().read_to_string(&mut notes).map_err(|e| CliError(e.to_string()))?;
            let v = call(&mut c, "create", json!({ "kind": "note", "vault": vault, "title": title, "notes": notes }))
                .await?;
            println!("{}", v["id"].as_str().unwrap_or_default());
        }
        Command::Edit(a) => {
            let mut c = connect().await?;
            let password = if a.generate_password {
                Some(c.call("generate", json!({ "kind": "password" })).await?.as_str().unwrap_or_default().to_owned())
            } else if a.password_stdin {
                Some(read_stdin_secret("Nova senha")?)
            } else {
                None
            };
            let totp = if a.totp_stdin { Some(read_stdin_secret("Segredo 2FA")?) } else { None };
            call(
                &mut c,
                "edit",
                json!({ "item": a.item, "vault": a.vault, "title": a.title, "username": a.username, "url": a.url, "notes": a.notes, "password": password, "totp": totp }),
            )
            .await?;
        }
        Command::Delete { item, vault } => {
            let mut c = connect().await?;
            call(&mut c, "delete", json!({ "item": item, "vault": vault })).await?;
        }
        Command::Generate { length, no_symbols, words, pin } => {
            // O gerador roda localmente, no núcleo: não precisa do daemon nem do cofre.
            use omapasswd_core::vault::generator as g;
            let value = match (words, pin) {
                (Some(w), _) => g::passphrase(&g::PassphraseOptions { words: w, ..Default::default() }),
                (_, Some(n)) => g::pin(n),
                _ => g::password(&g::PasswordOptions { length, symbols: !no_symbols, ..Default::default() }),
            }
            .map_err(|e| CliError(e.to_string()))?;
            println!("{}", value.as_str());
        }
        Command::Run(args) => return run(args).await,
        Command::Open => return Err(exec_gui(&[])),
        Command::Quick => return Err(exec_gui(&["--quick"])),
        Command::Backup(BackupCommand::Decrypt { file, out }) => {
            use omapasswd_core::backup;
            let bytes = std::fs::read(&file).map_err(|e| CliError(format!("{}: {e}", file.display())))?;
            let kind = backup::kind(&bytes).map_err(|e| CliError(e.to_string()))?;
            // Sem terminal, as respostas vêm uma por linha na entrada padrão.
            let mut lines = Vec::new();
            if !std::io::stdin().is_terminal() {
                let mut s = String::new();
                std::io::stdin().read_to_string(&mut s).map_err(|e| CliError(e.to_string()))?;
                lines = s.lines().map(str::to_owned).rev().collect();
            }
            let mut ask = |what: &str| -> R<zeroize::Zeroizing<String>> {
                match lines.pop() {
                    Some(l) => Ok(zeroize::Zeroizing::new(l)),
                    None => rpassword::prompt_password(format!("{what}: "))
                        .map(zeroize::Zeroizing::new)
                        .map_err(|e| CliError(e.to_string())),
                }
            };
            let plain = match kind {
                backup::Kind::Password => {
                    let pw = secrecy::SecretString::from(ask("Senha do backup")?.to_string());
                    backup::open(&bytes, backup::Secret::Password(&pw))
                }
                backup::Kind::Kit { .. } => {
                    let pw = secrecy::SecretString::from(ask("Senha mestra")?.to_string());
                    let sk = omapasswd_core::crypto::kdf::SecretKey::parse(&ask("Secret Key (OP1-…)")?)
                        .map_err(|e| CliError(format!("Secret Key: {e}")))?;
                    backup::open(&bytes, backup::Secret::Kit { password: &pw, secret_key: &sk })
                }
            }
            .map_err(|e| CliError(e.to_string()))?;
            let contents = backup::unpack(&plain).map_err(|e| CliError(e.to_string()))?;
            crate::daemon::backups::write_atomic(&out, &crate::daemon::backups::plain_json(&contents))
                .map_err(|e| CliError(format!("{}: {e}", out.display())))?;
            let items: usize = contents.manifest.accounts.iter().flat_map(|a| &a.vaults).map(|v| v.items.len()).sum();
            println!("{items} itens e {} anexos em {}", contents.attachments.len(), out.display());
            eprintln!("Atenção: o arquivo está em claro. Apague-o quando terminar.");
        }
        Command::Ssh(SshCommand::Setup { yes }) => {
            let path =
                std::path::PathBuf::from(std::env::var("HOME").unwrap_or_else(|_| ".".into())).join(".ssh/config");
            println!("Trecho para {}:\n", path.display());
            println!("{}", ssh_config_snippet());
            println!("Ou, só neste shell: export SSH_AUTH_SOCK={}", crate::paths::ssh_agent_socket().display());
            println!();
            let confirmed = yes || {
                print!("Acrescentar ao {}? [s/N] ", path.display());
                let _ = std::io::stdout().flush();
                let mut answer = String::new();
                std::io::stdin().read_line(&mut answer).map_err(|e| CliError(e.to_string()))?;
                matches!(answer.trim().to_lowercase().as_str(), "s" | "sim" | "y" | "yes")
            };
            if !confirmed {
                println!("Nada foi alterado.");
                return Ok(0);
            }
            match append_ssh_config(&path).map_err(|e| CliError(format!("{}: {e}", path.display())))? {
                true => println!("Acrescentado a {}.", path.display()),
                false => println!("{} já tem a configuração do omapasswd.", path.display()),
            }
        }
        Command::Skill(SkillCommand::Install { dir }) => {
            let dir = dir.unwrap_or_else(|| {
                std::path::PathBuf::from(std::env::var("HOME").unwrap_or_else(|_| ".".into()))
                    .join(".claude/skills/omapasswd")
            });
            std::fs::create_dir_all(&dir).map_err(|e| CliError(e.to_string()))?;
            let path = dir.join("SKILL.md");
            std::fs::write(&path, SKILL).map_err(|e| CliError(e.to_string()))?;
            println!("{}", path.display());
        }
    }
    Ok(0)
}

/// Troca este processo pela GUI. Só volta se não conseguir executá-la.
fn exec_gui(args: &[&str]) -> CliError {
    use std::os::unix::process::CommandExt;
    let gui = std::env::var("OMAPASSWD_GUI").unwrap_or_else(|_| "omapasswd-gui".into());
    let e = std::process::Command::new(&gui).args(args).exec();
    CliError(format!("não consegui abrir {gui}: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn env_files_and_masking() {
        let vars = parse_env_file(
            "# comentário\nDATABASE_URL=opw://Dev/Postgres/url\nexport NAME=\"valor com espaço\"\n\nX='y'\n",
        );
        assert_eq!(vars[0], ("DATABASE_URL".into(), "opw://Dev/Postgres/url".into()));
        assert_eq!(vars[1], ("NAME".into(), "valor com espaço".into()));
        assert_eq!(vars[2], ("X".into(), "y".into()));
        assert_eq!(mask("url=postgres://u:s3nha@h/db\n", &["postgres://u:s3nha@h/db".into()]), "url=<oculto>\n");
        assert_eq!(mask("abc", &["ab".into()]), "abc", "segredos curtos demais não são mascarados");
    }
}
