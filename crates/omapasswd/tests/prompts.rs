//! Aprovações: sempre abrem o painel, uma por vez, e só o painel que buscou o
//! pedido responde. Travar o cofre ou a desistência de quem pediu as encerra.

mod support;

use std::os::fd::RawFd;
use std::os::unix::net::UnixStream;
use std::time::Duration;

use omapasswd::client::{Client, ClientError};
use omapasswd::daemon::prompts::{Group, MAX_APPROVALS, PromptError};
use omapasswd::daemon::terminal::TerminalId;
use omapasswd_proto::ipc::{Role, codes};
use serde_json::{Value, json};
use support::PASSWORD;
use support::panel::{Env, code, event, settle, setup};
use tokio::task::JoinHandle;

type Reply = Result<Value, PromptError>;

const YES: fn() -> Value = || json!({ "approved": true });
const NO: fn() -> Value = || json!({ "approved": false });
const ALWAYS: fn() -> Value = || json!({ "approved": true, "remember": true });

/// Daemon destravado, com uma GUI conectada, como a da bandeja.
async fn unlocked(adjust: impl FnOnce(&mut omapasswd::daemon::session::Daemon)) -> (Env, Client) {
    let env = setup(adjust);
    let mut gui = env.gui().await;
    gui.call("unlock", json!({ "password": PASSWORD })).await.unwrap();
    event(&mut gui, "unlocked").await;
    (env, gui)
}

fn terminal(sid: i32) -> TerminalId {
    TerminalId { sid, tty: 34816, leader_start: 1 }
}

fn ssh(host: &str, sid: i32) -> Option<Group> {
    Some(Group::Ssh(("SHA256:chave".into(), host.into(), terminal(sid))))
}

/// Pede uma aprovação e espera a vez dela na fila antes de voltar.
async fn ask(env: &Env, kind: &'static str, n: usize, group: Option<Group>) -> JoinHandle<Reply> {
    let d = env.daemon.clone();
    // -1: não há conexão de quem pediu para vigiar.
    let asking =
        tokio::spawn(async move { d.ask(kind, json!({ "n": n }), group, -1 as RawFd).await.map(|(answer, _)| answer) });
    tokio::time::sleep(Duration::from_millis(60)).await;
    asking
}

async fn finish(asking: JoinHandle<Reply>) -> Reply {
    tokio::time::timeout(Duration::from_secs(5), asking).await.expect("pedido sem resposta").unwrap()
}

/// O painel da partida `n`, com o pedido buscado.
async fn open(env: &Env, n: usize) -> (Client, String, Value) {
    let id = env.panel.launch(n).await;
    let mut panel = env.gui().await;
    let prompt = panel.call("prompt.get", json!({ "id": id })).await.unwrap();
    (panel, id, prompt)
}

async fn answer(panel: &mut Client, id: &str, answer: Value) -> bool {
    let r = panel.call("prompt.answer", json!({ "id": id, "answer": answer })).await.unwrap();
    r["delivered"] == json!(true)
}

#[tokio::test]
async fn approvals_open_the_panel_even_with_a_gui_connected() {
    let (env, mut gui) = unlocked(|_| {}).await;
    for (n, kind) in [(1, "cli.approve"), (2, "ssh.sign")] {
        let asking = ask(&env, kind, n, None).await;
        let (mut panel, id, prompt) = open(&env, n).await;
        assert_eq!(prompt["kind"], json!(kind));
        assert_eq!(prompt["details"], json!({ "n": n }));
        assert!(answer(&mut panel, &id, YES()).await);
        assert_eq!(finish(asking).await, Ok(YES()));
        // O primeiro evento da GUI é o fim do pedido: `prompt` nunca chegou.
        assert_eq!(event(&mut gui, "prompt_closed").await["id"], json!(id));
        assert!(!answer(&mut panel, &id, YES()).await, "já respondido");
    }
}

#[tokio::test]
async fn requests_take_turns_and_only_the_shown_one_can_be_answered() {
    let (env, mut gui) = unlocked(|_| {}).await;
    let first = ask(&env, "ssh.sign", 1, None).await;
    let second = ask(&env, "ssh.sign", 2, None).await;
    let (mut panel, id, prompt) = open(&env, 1).await;
    assert_eq!(prompt["details"]["n"], json!(1));
    assert!(!answer(&mut gui, &id, YES()).await, "só o painel que buscou o pedido responde");
    settle().await;
    assert_eq!(env.panel.launches().len(), 1, "o segundo espera a vez");
    assert!(!first.is_finished());

    answer(&mut panel, &id, NO()).await;
    assert_eq!(finish(first).await, Ok(NO()));
    let (mut panel, id, prompt) = open(&env, 2).await;
    assert_eq!(prompt["details"]["n"], json!(2));
    answer(&mut panel, &id, YES()).await;
    assert_eq!(finish(second).await, Ok(YES()));
}

#[tokio::test]
async fn a_waiting_request_cannot_be_seen_or_answered() {
    let (env, mut gui) = unlocked(|_| {}).await;
    let _first = ask(&env, "ssh.sign", 1, None).await;
    let waiting = env.daemon.prompts.request_approval("ssh.sign", json!({ "n": 2 }), None).unwrap();
    let id = waiting.id().to_owned();
    assert_eq!(code(gui.call("prompt.get", json!({ "id": id })).await), codes::NOT_FOUND);
    assert!(!answer(&mut gui, &id, YES()).await);
    assert!(!env.daemon.prompts.answer(&id, YES()));
}

#[tokio::test]
async fn each_request_has_its_own_deadline() {
    let (env, mut gui) = unlocked(|d| d.prompts.approval_timeout = Duration::from_millis(1200)).await;
    let first = ask(&env, "ssh.sign", 1, None).await;
    let second = ask(&env, "ssh.sign", 2, None).await;
    let id = env.panel.launch(1).await;
    assert_eq!(finish(first).await, Err(PromptError::Timeout));
    assert_eq!(event(&mut gui, "prompt_closed").await["id"], json!(id));
    // Contado da partida do painel dele, e não de quando entrou na fila.
    env.panel.launch(2).await;
    tokio::time::sleep(Duration::from_millis(800)).await;
    assert!(!second.is_finished(), "o segundo tem o prazo inteiro");
    assert_eq!(finish(second).await, Err(PromptError::Timeout));
}

#[tokio::test]
async fn a_panel_that_dies_refuses_only_its_request() {
    let (env, _gui) = unlocked(|_| {}).await;
    let same = || Some(Group::Terminal(terminal(1)));
    let first = ask(&env, "cli.approve", 1, same()).await;
    let second = ask(&env, "cli.approve", 2, same()).await;
    let (panel, ..) = open(&env, 1).await;
    drop(panel);
    assert_eq!(finish(first).await, Err(PromptError::Closed));
    let (mut panel, id, _) = open(&env, 2).await;
    answer(&mut panel, &id, YES()).await;
    assert_eq!(finish(second).await, Ok(YES()));
}

#[tokio::test]
async fn too_many_requests_are_refused_at_once() {
    let (env, _gui) = unlocked(|_| {}).await;
    let waiting: Vec<_> = (0..MAX_APPROVALS)
        .map(|n| env.daemon.prompts.request_approval("ssh.sign", json!({ "n": n }), None).unwrap())
        .collect();
    let mut cli = Client::connect(&env.socket, Role::Cli, "terminal").await.unwrap();
    match cli.call("list", json!({})).await {
        Err(ClientError::Rpc(e)) => {
            assert_eq!(e.code, codes::DENIED);
            assert!(e.message.contains("demais"), "{}", e.message);
        }
        other => panic!("esperava a recusa, veio {other:?}"),
    }
    assert_eq!(env.panel.launch(1).await, waiting[0].id());
    settle().await;
    assert_eq!(env.panel.launches().len(), 1);
}

#[tokio::test]
async fn a_panel_that_cannot_start_does_not_block_the_queue() {
    let (env, _gui) = unlocked(|d| d.prompts.command = Some(vec!["/nao/existe/painel".into()])).await;
    for n in 1..3 {
        let asking = ask(&env, "cli.approve", n, None).await;
        assert!(matches!(finish(asking).await, Err(PromptError::Launch(_))));
    }
}

#[tokio::test]
async fn a_panel_that_never_connects_is_launched_again_with_the_same_id() {
    let (env, _gui) = unlocked(|d| d.prompts.relaunch_after = Duration::from_millis(600)).await;
    let _first = ask(&env, "ssh.sign", 1, None).await;
    let id = env.panel.launch(1).await;
    let _second = ask(&env, "ssh.sign", 2, None).await;
    settle().await;
    assert_eq!(env.panel.launches().len(), 1, "cedo demais para tentar de novo");
    tokio::time::sleep(Duration::from_millis(500)).await;
    let _third = ask(&env, "ssh.sign", 3, None).await;
    assert_eq!(env.panel.launch(2).await, id);
    // Com o painel conectado, não repete.
    let (_panel, ..) = open(&env, 1).await;
    tokio::time::sleep(Duration::from_millis(700)).await;
    let _fourth = ask(&env, "ssh.sign", 4, None).await;
    settle().await;
    assert_eq!(env.panel.launches().len(), 2);
}

#[tokio::test]
async fn one_answer_serves_the_requests_it_covers() {
    let term = |sid| Some(Group::Terminal(terminal(sid)));
    // (tipo, grupos na fila, resposta ao primeiro, quantos ela atende)
    let cases = [
        ("cli.approve", vec![term(1); 5], YES(), 5),
        ("cli.approve", vec![term(1); 5], NO(), 5),
        ("cli.approve", vec![term(1), term(2), term(1)], YES(), 2),
        ("cli.approve", vec![None, None], YES(), 1),
        ("ssh.sign", vec![ssh("vps", 1); 3], ALWAYS(), 3),
        ("ssh.sign", vec![ssh("vps", 1); 3], YES(), 1),
        ("ssh.sign", vec![ssh("vps", 1); 3], NO(), 1),
        ("ssh.sign", vec![ssh("vps", 1), ssh("outro", 1), ssh("vps", 2)], ALWAYS(), 1),
        // Encaminhados não têm grupo.
        ("ssh.sign", vec![None, None], ALWAYS(), 1),
    ];
    for (kind, groups, reply, served) in cases {
        let label = format!("{kind} {groups:?} {reply}");
        let (env, _gui) = unlocked(|_| {}).await;
        let total = groups.len();
        let mut asking = Vec::new();
        for (n, group) in groups.into_iter().enumerate() {
            asking.push(ask(&env, kind, n, group).await);
        }
        let (mut panel, id, _) = open(&env, 1).await;
        answer(&mut panel, &id, reply.clone()).await;
        settle().await;
        assert_eq!(asking.iter().filter(|a| a.is_finished()).count(), served, "{label}");
        for a in asking.into_iter().filter(|a| a.is_finished()) {
            assert_eq!(finish(a).await, Ok(reply.clone()), "{label}");
        }
        assert_eq!(env.panel.launches().len(), if served < total { 2 } else { 1 }, "{label}");
    }
}

#[tokio::test]
async fn a_refusal_is_not_remembered() {
    let (env, _gui) = unlocked(|_| {}).await;
    for n in 1..3 {
        let mut cli = Client::connect(&env.socket, Role::Cli, "terminal").await.unwrap();
        let listing = tokio::spawn(async move { cli.call("list", json!({})).await });
        let (mut panel, id, _) = open(&env, n).await;
        answer(&mut panel, &id, NO()).await;
        assert_eq!(code(listing.await.unwrap()), codes::DENIED);
    }
}

#[tokio::test]
async fn locking_refuses_everything_pending() {
    let (env, mut gui) = unlocked(|_| {}).await;
    let mut cli = Client::connect(&env.socket, Role::Cli, "terminal").await.unwrap();
    let listing = tokio::spawn(async move { cli.call("list", json!({})).await });
    let (mut panel, id, _) = open(&env, 1).await;
    let queued = ask(&env, "ssh.sign", 2, ssh("vps", 1)).await;
    gui.call("lock", json!(null)).await.unwrap();
    assert_eq!(code(listing.await.unwrap()), codes::DENIED);
    assert_eq!(finish(queued).await, Ok(NO()));
    assert_eq!(event(&mut panel, "prompt_closed").await["id"], json!(id));
    assert!(!answer(&mut panel, &id, YES()).await);
    assert!(env.daemon.session.lock().await.cli_approvals.is_empty());

    // Travado, um pedido novo é recusado sem abrir nada.
    assert_eq!(finish(ask(&env, "ssh.sign", 3, None).await).await, Ok(NO()));
    settle().await;
    assert_eq!(env.panel.launches().len(), 1);
}

#[tokio::test]
async fn an_approval_does_not_outlive_a_lock() {
    let (env, mut gui) = unlocked(|_| {}).await;
    let epoch = env.daemon.session.lock().await.lock_epoch;
    assert!(env.daemon.session.lock().await.still_granted(epoch));
    gui.call("lock", json!(null)).await.unwrap();
    assert!(!env.daemon.session.lock().await.still_granted(epoch));
    gui.call("unlock", json!({ "password": PASSWORD })).await.unwrap();
    let s = env.daemon.session.lock().await;
    assert!(!s.still_granted(epoch), "travou e destravou");
    assert!(s.still_granted(s.lock_epoch));
}

#[tokio::test]
async fn a_terminal_that_gives_up_leaves_the_screen_or_the_queue() {
    let (env, mut gui) = unlocked(|_| {}).await;
    // Cada um numa conexão; fechá-la é o Ctrl+C.
    let connect = || Client::connect(&env.socket, Role::Cli, "terminal");
    let list = |mut c: Client| tokio::spawn(async move { c.call("list", json!({})).await });
    let shown = list(connect().await.unwrap());
    settle().await;
    let queued = list(connect().await.unwrap());
    settle().await;
    let last = ask(&env, "ssh.sign", 3, None).await;
    let id = env.panel.launch(1).await;

    queued.abort();
    tokio::time::sleep(Duration::from_millis(1200)).await;
    assert_eq!(env.panel.launches().len(), 1, "o da tela continua");
    shown.abort();
    let closed = tokio::time::timeout(Duration::from_secs(2), event(&mut gui, "prompt_closed")).await.unwrap();
    assert_eq!(closed["id"], json!(id));
    let (mut panel, id, prompt) = open(&env, 2).await;
    assert_eq!(prompt["details"]["n"], json!(3), "o que desistiu na fila não aparece");
    answer(&mut panel, &id, YES()).await;
    assert_eq!(finish(last).await, Ok(YES()));
}

#[tokio::test]
async fn a_half_closed_connection_still_gets_its_answer() {
    use std::os::fd::AsRawFd;
    let (env, _gui) = unlocked(|_| {}).await;
    let (socket, client) = UnixStream::pair().unwrap();
    client.shutdown(std::net::Shutdown::Write).unwrap();
    let (d, fd) = (env.daemon.clone(), socket.as_raw_fd());
    let asking = tokio::spawn(async move { d.ask("ssh.sign", json!({}), None, fd).await.map(|(a, _)| a) });
    let (mut panel, id, _) = open(&env, 1).await;
    tokio::time::sleep(Duration::from_millis(1200)).await;
    answer(&mut panel, &id, YES()).await;
    assert_eq!(finish(asking).await, Ok(YES()));
}
