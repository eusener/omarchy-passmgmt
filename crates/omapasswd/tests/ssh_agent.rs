//! Agente SSH de ponta a ponta: `ssh-add -l` e `ssh` de verdade contra dois
//! `sshd` locais (sem root, cada um com a própria chave de host), com as
//! confirmações respondidas como a GUI faria. Confere o host de destino no
//! pedido, "lembrar até travar" por host, a recusa de pedidos encaminhados,
//! o desbloqueio sob demanda e a assinatura de commits Git.

mod support;

use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex};

use omapasswd::client::Client;
use omapasswd::daemon::{server, session::Daemon, ssh_agent};
use omapasswd_proto::ipc::{Role, codes};
use serde_json::{Value, json};
use support::PASSWORD;
use support::panel::FakePanel;

#[derive(Default)]
struct Answers {
    seen: Vec<(String, Value)>,
    queue: VecDeque<Value>,
}

/// Responde aos pedidos como a GUI: aprova ou nega assinaturas.
async fn answer_prompts(socket: PathBuf, answers: Arc<Mutex<Answers>>) {
    let mut gui = Client::connect(&socket, Role::Gui, "respondedor").await.unwrap();
    loop {
        let Ok((method, params)) = gui.next_notification().await else { return };
        if method != "prompt" {
            continue;
        }
        let kind = params["kind"].as_str().unwrap_or_default().to_owned();
        let answer = {
            let mut a = answers.lock().unwrap();
            a.seen.push((kind, params["details"].clone()));
            a.queue.pop_front().unwrap_or(json!({ "approved": true }))
        };
        gui.call("prompt.answer", json!({ "id": params["id"], "answer": answer })).await.unwrap();
    }
}

/// O painel de desbloqueio: destrava com a senha quando o daemon o abre.
async fn unlock_from_panel(socket: PathBuf, panel: FakePanel, answers: Arc<Mutex<Answers>>) {
    let id = panel.launch(1).await;
    let mut gui = Client::connect(&socket, Role::Gui, "painel").await.unwrap();
    let prompt = gui.call("prompt.get", json!({ "id": id })).await.unwrap();
    answers.lock().unwrap().seen.push(("unlock".into(), prompt["details"].clone()));
    gui.call("unlock", json!({ "password": PASSWORD })).await.unwrap();
}

struct Sshd {
    child: Child,
    port: u16,
    host_key: String,
}

impl Drop for Sshd {
    fn drop(&mut self) {
        let _ = self.child.kill();
    }
}

fn free_port() -> u16 {
    std::net::TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port()
}

fn sshd(dir: &Path, name: &str, authorized: &str) -> Sshd {
    let d = dir.join(name);
    std::fs::create_dir_all(&d).unwrap();
    let key = d.join("host");
    assert!(
        Command::new("ssh-keygen").args(["-q", "-t", "ed25519", "-N", "", "-f"]).arg(&key).status().unwrap().success()
    );
    std::fs::write(d.join("authorized_keys"), format!("{authorized}\n")).unwrap();
    let port = free_port();
    std::fs::write(
        d.join("sshd_config"),
        format!(
            "Port {port}\nListenAddress 127.0.0.1\nHostKey {key}\nAuthorizedKeysFile {ak}\nPidFile {pid}\nStrictModes no\n\
             UsePAM no\nPasswordAuthentication no\nKbdInteractiveAuthentication no\nAllowAgentForwarding yes\nLogLevel ERROR\n",
            key = key.display(),
            ak = d.join("authorized_keys").display(),
            pid = d.join("sshd.pid").display(),
        ),
    )
    .unwrap();
    // /usr/bin no Arch, /usr/sbin no Debian e no Ubuntu (o CI).
    let sshd = ["/usr/bin/sshd", "/usr/sbin/sshd"]
        .into_iter()
        .find(|p| std::path::Path::new(p).exists())
        .expect("sshd não encontrado");
    let child = Command::new(sshd).arg("-D").arg("-e").arg("-f").arg(d.join("sshd_config")).spawn().unwrap();
    for _ in 0..50 {
        if std::net::TcpStream::connect(("127.0.0.1", port)).is_ok() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    let pubkey = std::fs::read_to_string(d.join("host.pub")).unwrap();
    let host_key = pubkey.split_whitespace().nth(1).unwrap().to_owned();
    Sshd { child, port, host_key }
}

fn ssh_args(agent: &Path, known_hosts: &Path, port: u16) -> Vec<String> {
    vec![
        "-F".into(),
        "/dev/null".into(),
        "-o".into(),
        format!("IdentityAgent={}", agent.display()),
        "-o".into(),
        format!("UserKnownHostsFile={}", known_hosts.display()),
        "-o".into(),
        "StrictHostKeyChecking=yes".into(),
        "-o".into(),
        "BatchMode=yes".into(),
        "-p".into(),
        port.to_string(),
    ]
}

/// `ssh` num processo separado (bloqueante), para o daemon continuar respondendo.
async fn run(cmd: &'static str, args: Vec<String>, envs: Vec<(String, String)>) -> (bool, String) {
    tokio::task::spawn_blocking(move || {
        let out = Command::new(cmd).args(&args).envs(envs).stdin(Stdio::null()).output().unwrap();
        (
            out.status.success(),
            format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr)),
        )
    })
    .await
    .unwrap()
}

fn sign_prompts(a: &Arc<Mutex<Answers>>) -> Vec<Value> {
    a.lock().unwrap().seen.iter().filter(|(k, _)| k == "ssh.sign").map(|(_, d)| d.clone()).collect()
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn ssh_agent_with_real_ssh_and_sshd() {
    unsafe { std::env::set_var("OMAPASSWD_TEST_KDF_FLOOR", "1") };
    let s = support::start().await;
    let dir = tempfile::tempdir().unwrap();
    let socket = dir.path().join("rt/daemon.sock");
    let agent = dir.path().join("rt/ssh-agent.sock");
    let mut daemon = Daemon::new(dir.path().join("data"));
    let panel = FakePanel::new(dir.path());
    daemon.prompts.command = Some(panel.command.clone());
    tokio::spawn(ssh_agent::serve(server::bind(&agent).unwrap(), daemon.clone()));
    tokio::spawn(server::serve(server::bind(&socket).unwrap(), daemon));
    let mut gui = Client::connect(&socket, Role::Gui, "teste").await.unwrap();
    let invite = {
        let db = s.pool.get().await.unwrap();
        omapasswd_server::invites::create(&db, 3600, "teste").await.unwrap()
    };
    let req = |fp: Option<&str>| json!({ "server_url": s.url, "invite": invite, "email": "ana@exemplo.com", "password": PASSWORD, "fingerprint": fp });
    let fp = gui.call("account.register", req(None)).await.unwrap()["fingerprint"].as_str().unwrap().to_owned();
    gui.call("account.register", req(Some(&fp))).await.unwrap();
    gui.call("sync", json!(null)).await.unwrap();
    let vault = gui.call("vaults", json!(null)).await.unwrap()[0]["vault_id"].clone();
    let answers = Arc::new(Mutex::new(Answers::default()));
    tokio::spawn(answer_prompts(socket.clone(), answers.clone()));

    // Uma chave gerada no cofre e outra importada (com senha), fora do agente.
    let a = gui.call("ssh.generate", json!({ "vault": vault, "title": "Notebook", "kind": "ed25519" })).await.unwrap();
    let file = dir.path().join("id_antiga");
    assert!(
        Command::new("ssh-keygen")
            .args(["-q", "-t", "ed25519", "-N", "senha da chave", "-C", "antiga", "-f"])
            .arg(&file)
            .status()
            .unwrap()
            .success()
    );
    let r = gui.call("ssh.import", json!({ "vault": vault, "path": file })).await;
    assert!(matches!(r, Err(omapasswd::client::ClientError::Rpc(ref e)) if e.code == codes::PASSPHRASE_REQUIRED));
    let b =
        gui.call("ssh.import", json!({ "vault": vault, "path": file, "passphrase": "senha da chave" })).await.unwrap();
    let set = |id: &Value, key: &str, value: bool| {
        let (vault, id, socket) = (vault.clone(), id.clone(), socket.clone());
        let key = key.to_owned();
        async move {
            let mut c = Client::connect(&socket, Role::Gui, "edicao").await.unwrap();
            let mut item =
                c.call("get", json!({ "vault": vault, "item": id, "reveal": true })).await.unwrap()["item"].clone();
            item["data"][key.as_str()] = json!(value);
            c.call("item.save", json!({ "vault": vault, "item": item })).await.unwrap();
        }
    };
    set(&b["id"], "use_in_agent", false).await;

    let env = vec![("SSH_AUTH_SOCK".to_owned(), agent.display().to_string())];
    let (ok, out) = run("ssh-add", vec!["-l".into()], env.clone()).await;
    assert!(ok, "{out}");
    assert!(out.contains(a["fingerprint"].as_str().unwrap()), "{out}");
    assert!(!out.contains(b["fingerprint"].as_str().unwrap()), "chave fora do agente não aparece: {out}");

    // Dois servidores, com nomes no known_hosts.
    let pubkey = a["public_key"].as_str().unwrap().to_owned();
    let one = sshd(dir.path(), "um", &pubkey);
    let two = sshd(dir.path(), "dois", &pubkey);
    let kh = dir.path().join("known_hosts");
    std::fs::write(
        &kh,
        format!(
            "vps-um ssh-ed25519 {k1}\n[127.0.0.1]:{p1} ssh-ed25519 {k1}\nvps-dois ssh-ed25519 {k2}\n[127.0.0.1]:{p2} ssh-ed25519 {k2}\n",
            k1 = one.host_key,
            p1 = one.port,
            k2 = two.host_key,
            p2 = two.port,
        ),
    )
    .unwrap();
    unsafe { std::env::set_var("OMAPASSWD_SSH_KNOWN_HOSTS", &kh) };
    let ssh_to = |port: u16, cmd: &str| {
        let mut args = ssh_args(&agent, &kh, port);
        args.extend(["127.0.0.1".into(), cmd.into()]);
        args
    };

    // Primeiro acesso: o pedido mostra o host de destino; "lembrar até travar".
    answers.lock().unwrap().queue.push_back(json!({ "approved": true, "remember": true }));
    let (ok, out) = run("ssh", ssh_to(one.port, "true"), vec![]).await;
    assert!(ok, "{out}");
    let p = sign_prompts(&answers);
    assert_eq!(p.len(), 1);
    assert_eq!(p[0]["host"], json!("vps-um"));
    assert_eq!(p[0]["key"], json!("Notebook"));
    assert_eq!(p[0]["process"], json!("ssh"));
    assert_eq!(p[0]["forwarded"], json!(false));
    // Mesmo host e terminal: sem novo pedido.
    let (ok, out) = run("ssh", ssh_to(one.port, "true"), vec![]).await;
    assert!(ok, "{out}");
    assert_eq!(sign_prompts(&answers).len(), 1);
    // Outro host: nova confirmação, com o novo host.
    let (ok, out) = run("ssh", ssh_to(two.port, "true"), vec![]).await;
    assert!(ok, "{out}");
    let p = sign_prompts(&answers);
    assert_eq!(p.len(), 2);
    assert_eq!(p[1]["host"], json!("vps-dois"));
    // Negado: nada é assinado.
    answers.lock().unwrap().queue.push_back(json!({ "approved": false }));
    let (ok, _) = run("ssh", ssh_to(two.port, "true"), vec![]).await;
    assert!(!ok);

    // Encaminhado (ForwardAgent): do servidor um para o dois, recusado sem a opção da chave.
    let inner = format!(
        "ssh -F /dev/null -o IdentityAgent=SSH_AUTH_SOCK -o UserKnownHostsFile={kh} -o StrictHostKeyChecking=yes -o BatchMode=yes -p {p2} 127.0.0.1 true",
        kh = kh.display(),
        p2 = two.port
    );
    let mut forward = ssh_args(&agent, &kh, one.port);
    forward.extend(["-A".into(), "127.0.0.1".into(), inner.clone()]);
    let before = sign_prompts(&answers).len();
    let (ok, out) = run("ssh", forward.clone(), vec![]).await;
    assert!(!ok, "encaminhado deveria falhar: {out}");
    assert_eq!(sign_prompts(&answers).len(), before, "recusado sem perguntar");
    // Com "permitir encaminhamento": pergunta mostrando os dois hosts, a cada uso.
    set(&a["id"], "allow_forwarding", true).await;
    let (ok, out) = run("ssh", forward, vec![]).await;
    assert!(ok, "{out}");
    let p = sign_prompts(&answers);
    let last = p.last().unwrap();
    assert_eq!(last["forwarded"], json!(true));
    assert_eq!(last["via"], json!("vps-um"));
    assert_eq!(last["host"], json!("vps-dois"));
    assert_eq!(last["can_remember"], json!(false));

    // Cofre travado: o agente pede o desbloqueio; as aprovações lembradas caem.
    gui.call("lock", json!(null)).await.unwrap();
    tokio::spawn(unlock_from_panel(socket.clone(), panel, answers.clone()));
    let (ok, out) = run("ssh-add", vec!["-l".into()], env.clone()).await;
    assert!(ok, "{out}");
    assert!(answers.lock().unwrap().seen.iter().any(|(k, d)| k == "unlock" && d["requested_by"] == "ssh"));
    let before = sign_prompts(&answers).len();
    let (ok, out) = run("ssh", ssh_to(one.port, "true"), vec![]).await;
    assert!(ok, "{out}");
    assert_eq!(sign_prompts(&answers).len(), before + 1, "aprovação lembrada caiu ao travar");

    // Commit assinado com SSH pelo agente.
    let repo = dir.path().join("repo");
    std::fs::create_dir_all(&repo).unwrap();
    let signers = dir.path().join("allowed_signers");
    std::fs::write(&signers, format!("ana@exemplo.com {pubkey}\n")).unwrap();
    let git = |args: &[&str]| {
        let mut v: Vec<String> = vec![
            "-C".into(),
            repo.display().to_string(),
            "-c".into(),
            "user.name=Ana".into(),
            "-c".into(),
            "user.email=ana@exemplo.com".into(),
            "-c".into(),
            "gpg.format=ssh".into(),
            "-c".into(),
            format!("user.signingkey=key::{pubkey}"),
            "-c".into(),
            format!("gpg.ssh.allowedSignersFile={}", signers.display()),
        ];
        v.extend(args.iter().map(|s| s.to_string()));
        v
    };
    let genv = vec![
        ("SSH_AUTH_SOCK".to_owned(), agent.display().to_string()),
        ("GIT_CONFIG_GLOBAL".to_owned(), "/dev/null".to_owned()),
        ("GIT_CONFIG_NOSYSTEM".to_owned(), "1".to_owned()),
    ];
    assert!(run("git", git(&["init", "-q"]), genv.clone()).await.0);
    let (ok, out) = run("git", git(&["commit", "-S", "--allow-empty", "-q", "-m", "assinado"]), genv.clone()).await;
    assert!(ok, "{out}");
    assert_eq!(sign_prompts(&answers).last().unwrap()["namespace"], json!("git"));
    let (ok, out) = run("git", git(&["log", "--show-signature", "-1"]), genv).await;
    assert!(ok && out.contains("Good \"git\" signature"), "{out}");
}

#[test]
fn ssh_setup_asks_before_touching_the_config() {
    let home = tempfile::tempdir().unwrap();
    let bin = env!("CARGO_BIN_EXE_omapasswd");
    let config = home.path().join(".ssh/config");
    let run = |answer: &str| {
        let mut child = Command::new(bin)
            .args(["ssh", "setup"])
            .env("HOME", home.path())
            .env("XDG_RUNTIME_DIR", "/run/user/1000")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        use std::io::Write;
        child.stdin.take().unwrap().write_all(answer.as_bytes()).unwrap();
        let out = child.wait_with_output().unwrap();
        assert!(out.status.success());
        String::from_utf8(out.stdout).unwrap()
    };
    let out = run("n\n");
    assert!(out.contains("IdentityAgent \"${XDG_RUNTIME_DIR}/omapasswd/ssh-agent.sock\""), "{out}");
    assert!(!config.exists(), "sem confirmação, nada muda");
    std::fs::create_dir_all(config.parent().unwrap()).unwrap();
    std::fs::write(&config, "Host vps\n    HostName 203.0.113.7\n").unwrap();
    run("s\n");
    let text = std::fs::read_to_string(&config).unwrap();
    assert!(text.starts_with("Host vps\n"), "o que havia continua: {text}");
    assert!(text.contains("IdentityAgent"));
    run("s\n");
    assert_eq!(std::fs::read_to_string(&config).unwrap(), text, "não duplica");
}
