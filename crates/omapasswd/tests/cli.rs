//! O CLI de verdade (subprocesso) contra um daemon de teste e o servidor real.

mod support;

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use omapasswd::client::Client;
use omapasswd::daemon::{server, session::Daemon};
use omapasswd_proto::ipc::Role;
use serde_json::{Value, json};
use support::PASSWORD;
use support::panel::{FakePanel, respond};

struct Env {
    dir: tempfile::TempDir,
    daemon: Daemon,
    gui: Client,
    prompts: Arc<AtomicUsize>,
}

struct Out {
    code: i32,
    stdout: String,
    stderr: String,
}

impl Env {
    async fn cli(&self, args: &[&str]) -> Out {
        self.cli_with(args, None, &[]).await
    }

    async fn cli_with(&self, args: &[&str], stdin: Option<&str>, extra_env: &[(&str, &str)]) -> Out {
        use tokio::io::AsyncWriteExt;
        let mut cmd = tokio::process::Command::new(env!("CARGO_BIN_EXE_omapasswd"));
        cmd.args(args)
            .env("OMAPASSWD_RUNTIME_DIR", self.dir.path().join("rt"))
            .env_remove("WAYLAND_DISPLAY")
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped());
        for (k, v) in extra_env {
            cmd.env(k, v);
        }
        let mut child = cmd.spawn().unwrap();
        let mut input = child.stdin.take().unwrap();
        if let Some(s) = stdin {
            input.write_all(s.as_bytes()).await.unwrap();
        }
        drop(input);
        let out = child.wait_with_output().await.unwrap();
        Out {
            code: out.status.code().unwrap_or(-1),
            stdout: String::from_utf8_lossy(&out.stdout).into(),
            stderr: String::from_utf8_lossy(&out.stderr).into(),
        }
    }
}

/// Daemon destravado com uma conta sincronizada e um painel que aprova terminais.
async fn setup(approve: bool) -> Env {
    setup_with(approve, std::time::Duration::ZERO).await
}

/// `delay`: quanto o painel leva para responder.
async fn setup_with(approve: bool, delay: std::time::Duration) -> Env {
    let s = support::start().await;
    let new = support::register(&s, "eu@exemplo.com").await;
    let dir = tempfile::tempdir().unwrap();
    let socket = dir.path().join("rt/daemon.sock");
    let mut daemon = Daemon::new(dir.path().join("data"));
    let panel = FakePanel::new(dir.path());
    daemon.prompts.command = Some(panel.command.clone());
    tokio::spawn(server::serve(server::bind(&socket).unwrap(), daemon.clone()));
    let mut gui = Client::connect(&socket, Role::Gui, "gui").await.unwrap();
    gui.call(
        "account.add",
        json!({ "server_url": s.url, "email": "eu@exemplo.com", "password": PASSWORD, "secret_key": new.secret_key.to_display().to_string(), "fingerprint": s.identity.fingerprint() }),
    )
    .await
    .unwrap();
    gui.call("sync", json!(null)).await.unwrap();
    std::mem::forget(s);
    let prompts = Arc::new(AtomicUsize::new(0));
    let count = prompts.clone();
    respond(socket, panel, move |_| {
        count.fetch_add(1, Ordering::SeqCst);
        if !delay.is_zero() {
            tokio::task::block_in_place(|| std::thread::sleep(delay));
        }
        json!({ "approved": approve })
    });
    Env { dir, daemon, gui, prompts }
}

#[tokio::test]
async fn create_read_list_get_totp_edit_delete() {
    let env = setup(true).await;
    let created = env.cli(&["create", "login", "--title", "GitHub", "--username", "eu", "--generate-password"]).await;
    assert_eq!(created.code, 0, "{}", created.stderr);
    let id = created.stdout.trim().to_owned();

    // read: sem quebra de linha, código 0.
    let r = env.cli(&["read", "opw://Pessoal/GitHub/usuario"]).await;
    assert_eq!((r.code, r.stdout.as_str()), (0, "eu"));
    let pw = env.cli(&["read", "opw://Pessoal/GitHub/senha"]).await.stdout;
    assert_eq!(pw.chars().count(), 20);

    // list --json: sem segredos.
    let l = env.cli(&["list", "--vault", "Pessoal", "--json"]).await;
    let list: Value = serde_json::from_str(&l.stdout).unwrap();
    assert_eq!(list[0]["title"], json!("GitHub"));
    assert!(!l.stdout.contains(&pw));
    // get oculta; --reveal mostra.
    assert!(!env.cli(&["get", "GitHub", "--json"]).await.stdout.contains(&pw));
    assert!(env.cli(&["get", "GitHub", "--reveal", "--json"]).await.stdout.contains(&pw));
    // search.
    let found: Value = serde_json::from_str(&env.cli(&["search", "git", "--json"]).await.stdout).unwrap();
    assert_eq!(found.as_array().unwrap().len(), 1);

    // 2FA pela entrada padrão, depois o código.
    let e = env.cli_with(&["edit", "GitHub", "--totp-stdin"], Some("JBSWY3DPEHPK3PXP\n"), &[]).await;
    assert_eq!(e.code, 0, "{}", e.stderr);
    let t = env.cli(&["totp", "GitHub"]).await;
    assert_eq!(t.code, 0);
    assert_eq!(t.stdout.trim().len(), 6);
    assert!(t.stdout.trim().chars().all(|c| c.is_ascii_digit()));
    // Em JSON, com o tempo restante do código.
    let j: Value = serde_json::from_str(&env.cli(&["totp", "GitHub", "--json"]).await.stdout).unwrap();
    assert_eq!(j["code"].as_str().unwrap().len(), 6);
    assert!((1..=30).contains(&j["remaining"].as_u64().unwrap()));
    // Item sem 2FA: erro claro e saída 1.
    let none = env.cli(&["totp", "GitHub-inexistente"]).await;
    assert_eq!(none.code, 1);

    // Ambiguidade: dois itens com o mesmo nome.
    env.cli(&["create", "login", "--title", "GitHub", "--username", "outro"]).await;
    let amb = env.cli(&["read", "opw://Pessoal/GitHub/usuario"]).await;
    assert_eq!(amb.code, 1);
    assert!(amb.stderr.contains(&id), "lista os ids: {}", amb.stderr);

    // delete manda para a lixeira.
    assert_eq!(env.cli(&["delete", &id]).await.code, 0);
    let l: Value = serde_json::from_str(&env.cli(&["list", "--json"]).await.stdout).unwrap();
    assert_eq!(l.as_array().unwrap().len(), 1);
}

#[tokio::test]
async fn run_injects_and_masks_secrets_without_touching_the_env_file() {
    let env = setup(true).await;
    env.cli_with(
        &["create", "login", "--title", "Postgres", "--password-stdin"],
        Some("postgres://u:s3nha-longa@h/db"),
        &[],
    )
    .await;
    let envfile = env.dir.path().join(".env");
    std::fs::write(&envfile, "DATABASE_URL=opw://Pessoal/Postgres/senha\nPLAIN=normal\n").unwrap();
    let ef = envfile.to_str().unwrap();

    let masked = env.cli(&["run", "--env-file", ef, "--", "sh", "-c", "echo url=$DATABASE_URL plain=$PLAIN"]).await;
    assert_eq!(masked.code, 0, "{}", masked.stderr);
    assert_eq!(masked.stdout.trim(), "url=<oculto> plain=normal");
    // O filho recebe o valor real.
    let check = env
        .cli(&[
            "run",
            "--env-file",
            ef,
            "--",
            "sh",
            "-c",
            "test \"$DATABASE_URL\" = 'postgres://u:s3nha-longa@h/db' && echo certo",
        ])
        .await;
    assert_eq!(check.stdout.trim(), "certo");
    let raw = env.cli(&["run", "--no-masking", "--env-file", ef, "--", "sh", "-c", "echo $DATABASE_URL"]).await;
    assert_eq!(raw.stdout.trim(), "postgres://u:s3nha-longa@h/db");
    // O .env continua só com a referência; o código de saída do filho é repassado.
    assert_eq!(std::fs::read_to_string(&envfile).unwrap(), "DATABASE_URL=opw://Pessoal/Postgres/senha\nPLAIN=normal\n");
    assert_eq!(env.cli(&["run", "--", "sh", "-c", "exit 3"]).await.code, 3);
}

#[tokio::test]
async fn secrets_are_never_accepted_as_arguments() {
    let env = setup(true).await;
    let r = env.cli(&["create", "login", "--title", "VPS", "--password=xyz"]).await;
    assert_eq!(r.code, 1);
    let ok = env.cli(&["create", "login", "--title", "VPS", "--username", "root", "--generate-password"]).await;
    assert_eq!(ok.code, 0);
}

#[tokio::test]
async fn locked_vault_without_tty_or_gui_fails_fast() {
    let env = setup(true).await;
    env.gui_lock().await;
    let started = std::time::Instant::now();
    let r = env.cli(&["read", "opw://Pessoal/x/senha"]).await;
    assert_eq!(r.code, 1);
    assert!(r.stderr.contains("cofre travado"), "{}", r.stderr);
    assert!(started.elapsed().as_secs() < 5, "não fica esperando");
}

impl Env {
    async fn gui_lock(&self) {
        let mut c = Client::connect(&self.dir.path().join("rt/daemon.sock"), Role::Gui, "x").await.unwrap();
        c.call("lock", json!(null)).await.unwrap();
    }
}

#[tokio::test]
async fn terminal_approval_is_per_session_and_dropped_on_lock() {
    let env = setup(true).await;
    env.cli(&["create", "login", "--title", "A"]).await;
    assert_eq!(env.prompts.load(Ordering::SeqCst), 1, "primeiro uso pede aprovação");
    env.cli(&["list"]).await;
    env.cli(&["search", "a"]).await;
    assert_eq!(env.prompts.load(Ordering::SeqCst), 1, "mesmo terminal reaproveita");
    // Outro processo numa sessão nova (setsid) pede de novo.
    let other = env.cli(&["--help"]).await;
    assert_eq!(other.code, 0);
    let setsid = tokio::process::Command::new("setsid")
        .args(["-w", env!("CARGO_BIN_EXE_omapasswd"), "list"])
        .env("OMAPASSWD_RUNTIME_DIR", env.dir.path().join("rt"))
        .stdin(std::process::Stdio::null())
        .output()
        .await
        .unwrap();
    assert!(setsid.status.success(), "{}", String::from_utf8_lossy(&setsid.stderr));
    assert_eq!(env.prompts.load(Ordering::SeqCst), 2, "sessão nova pede de novo");
    // Travar revoga.
    env.gui_lock().await;
    let mut gui = Client::connect(&env.dir.path().join("rt/daemon.sock"), Role::Gui, "x").await.unwrap();
    gui.call("unlock", json!({ "password": PASSWORD })).await.unwrap();
    env.cli(&["list"]).await;
    assert_eq!(env.prompts.load(Ordering::SeqCst), 3, "depois de travar, pede de novo");
    let _ = (&env.daemon, &env.gui);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn parallel_commands_in_one_terminal_share_the_answer() {
    for (approve, code) in [(true, 0), (false, 1)] {
        let env = setup_with(approve, std::time::Duration::from_millis(1500)).await;
        let list = || env.cli(&["list"]);
        let (a, b, c, d, e) = tokio::join!(list(), list(), list(), list(), list());
        for r in [a, b, c, d, e] {
            assert_eq!(r.code, code, "{}", r.stderr);
        }
        assert_eq!(env.prompts.load(Ordering::SeqCst), 1);
    }
}

#[tokio::test]
async fn denied_terminal_gets_nothing() {
    let env = setup(false).await;
    let r = env.cli(&["list"]).await;
    assert_eq!(r.code, 1);
    assert!(r.stderr.contains("negado"), "{}", r.stderr);
}

#[tokio::test]
async fn account_switch_scopes_commands_to_one_account() {
    let env = setup(true).await;
    let data = env.dir.path().join("cli-data");
    let e = [("OMAPASSWD_DATA_DIR", data.to_str().unwrap())];
    env.cli_with(&["create", "login", "--title", "Item"], None, &e).await;
    assert_eq!(env.cli_with(&["account", "switch", "eu@exemplo.com"], None, &e).await.code, 0);
    let l: Value = serde_json::from_str(&env.cli_with(&["list", "--json"], None, &e).await.stdout).unwrap();
    assert_eq!(l.as_array().unwrap().len(), 1, "a conta escolhida continua vendo o item");
    assert_eq!(env.cli_with(&["account", "switch", "ninguem@x.com"], None, &e).await.code, 1);
    assert_eq!(env.cli_with(&["account", "switch"], None, &e).await.code, 0);
}

#[tokio::test]
async fn generate_and_skill_install() {
    let env = setup(true).await;
    let g = env.cli(&["generate"]).await;
    assert_eq!(g.stdout.trim().chars().count(), 20);
    let words = env.cli(&["generate", "--words", "4"]).await;
    assert_eq!(words.stdout.trim().split('-').count(), 4);
    let target = env.dir.path().join("skills/omapasswd");
    let s = env.cli(&["skill", "install", "--dir", target.to_str().unwrap()]).await;
    assert_eq!(s.code, 0);
    assert_eq!(s.stdout.trim(), target.join("SKILL.md").to_str().unwrap());
    assert!(std::fs::read_to_string(target.join("SKILL.md")).unwrap().contains("opw://"));
}
