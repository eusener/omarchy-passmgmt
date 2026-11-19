//! O hook "lock" do Omarchy que o pacote entrega (`pkgbuild/omarchy-lock-hook`):
//! trava o cofre com o serviço ativo, não inicia o serviço só para travar e
//! não falha sem o omapasswd instalado.

use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

fn hook() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../pkgbuild/omarchy-lock-hook")
}

fn script(dir: &Path, name: &str, body: &str) {
    let path = dir.join(name);
    std::fs::write(&path, format!("#!/bin/sh\n{body}\n")).unwrap();
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
}

/// Uma pasta de `PATH` só com o necessário: o `timeout` do sistema, um
/// `systemctl` que diz se o serviço está ativo e, se pedido, um `omapasswd`
/// que anota os argumentos.
fn bin(dir: &Path, active: bool, with_omapasswd: bool) -> PathBuf {
    let bin = dir.join("bin");
    std::fs::create_dir(&bin).unwrap();
    std::os::unix::fs::symlink("/usr/bin/timeout", bin.join("timeout")).unwrap();
    let log = dir.join("calls");
    script(
        &bin,
        "systemctl",
        &format!("echo \"systemctl $*\" >> {}\nexit {}", log.display(), if active { 0 } else { 3 }),
    );
    if with_omapasswd {
        script(&bin, "omapasswd", &format!("echo \"omapasswd $*\" >> {}", log.display()));
    }
    bin
}

fn run(bin: &Path) -> std::process::ExitStatus {
    Command::new("/bin/bash").arg(hook()).env_clear().env("PATH", bin).status().unwrap()
}

fn calls(dir: &Path) -> String {
    std::fs::read_to_string(dir.join("calls")).unwrap_or_default()
}

#[test]
fn locks_the_vault_when_the_service_is_active() {
    let dir = tempfile::tempdir().unwrap();
    let bin = bin(dir.path(), true, true);
    assert!(run(&bin).success());
    // `omapasswd lock` roda em segundo plano: espera ele anotar a chamada.
    let deadline = Instant::now() + Duration::from_secs(5);
    while !calls(dir.path()).contains("omapasswd lock") {
        assert!(Instant::now() < deadline, "o hook não chamou omapasswd lock: {}", calls(dir.path()));
        std::thread::sleep(Duration::from_millis(20));
    }
    assert!(calls(dir.path()).contains("systemctl --user --quiet is-active omapasswd.service"));
}

#[test]
fn does_not_start_the_service_just_to_lock() {
    let dir = tempfile::tempdir().unwrap();
    let bin = bin(dir.path(), false, true);
    assert!(run(&bin).success());
    std::thread::sleep(Duration::from_millis(200));
    // Só a consulta ao systemctl; nenhuma chamada ao omapasswd.
    assert!(calls(dir.path()).contains("is-active omapasswd.service"), "{}", calls(dir.path()));
    assert!(!calls(dir.path()).contains("omapasswd lock"), "{}", calls(dir.path()));
}

#[test]
fn exits_quietly_without_omapasswd() {
    let dir = tempfile::tempdir().unwrap();
    let bin = bin(dir.path(), true, false);
    assert!(run(&bin).success());
    assert!(calls(dir.path()).is_empty(), "{}", calls(dir.path()));
}

#[test]
fn the_package_installs_the_hook() {
    let pkgbuild =
        std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("../../pkgbuild/PKGBUILD")).unwrap();
    assert!(pkgbuild.contains(r#"pkgbuild/omarchy-lock-hook "$pkgdir/usr/share/omapasswd/omarchy/lock-hook""#));
}
