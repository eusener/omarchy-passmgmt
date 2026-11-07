//! O daemon de verdade, com a memória protegida: crash não vira core dump e a
//! memória não é legível por outro processo do mesmo usuário.

use std::process::{Command, Stdio};
use std::time::Duration;

fn daemon() -> (tempfile::TempDir, std::process::Child) {
    let dir = tempfile::tempdir().unwrap();
    let child = Command::new(env!("CARGO_BIN_EXE_omapasswd"))
        .arg("daemon")
        .env("OMAPASSWD_RUNTIME_DIR", dir.path().join("rt"))
        .env("OMAPASSWD_DATA_DIR", dir.path().join("data"))
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    // Espera o socket aparecer.
    for _ in 0..100 {
        if dir.path().join("rt/daemon.sock").exists() {
            break;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    (dir, child)
}

#[test]
fn memory_is_not_readable_by_the_same_user() {
    let (_dir, mut child) = daemon();
    let pid = child.id();
    let status = std::fs::read_to_string(format!("/proc/{pid}/status")).unwrap();
    let mem_denied = std::fs::File::open(format!("/proc/{pid}/mem")).is_err();
    let environ_denied = std::fs::read(format!("/proc/{pid}/environ")).is_err();
    child.kill().unwrap();
    child.wait().unwrap();
    assert!(mem_denied && environ_denied, "memória e ambiente do processo precisam ser negados");
    let _ = status;
}

#[test]
fn crash_does_not_produce_a_core_dump() {
    if Command::new("coredumpctl").arg("--version").output().is_err() {
        eprintln!("coredumpctl ausente; teste ignorado");
        return;
    }
    let (_dir, mut child) = daemon();
    let pid = child.id();
    // SIGABRT gera core por padrão. (Um SIGSEGV mandado por kill() não serve:
    // o tratador de estouro de pilha do Rust o engole, pois não é uma falha real.)
    unsafe { libc::kill(pid as i32, libc::SIGABRT) };
    child.wait().unwrap();
    std::thread::sleep(Duration::from_secs(2));
    let list = Command::new("coredumpctl").args(["list", "--no-pager", "--no-legend"]).output().unwrap();
    let text = String::from_utf8_lossy(&list.stdout);
    assert!(
        !text.lines().any(|l| l.split_whitespace().any(|w| w == pid.to_string())),
        "core dump do daemon gravado:\n{text}"
    );
}
