//! Copiar pelo daemon: `wl-copy --sensitive`, limpeza só se o conteúdo ainda
//! for o segredo, e erro claro sem Wayland. `wl-copy` e `wl-paste` falsos no
//! PATH guardam a "área de transferência" num arquivo.

mod support;

use std::os::unix::fs::PermissionsExt;
use std::time::Duration;

use omapasswd::client::Client;
use omapasswd::daemon::{server, session::Daemon};
use omapasswd_core::vault::item::{Item, ItemData, Login};
use omapasswd_proto::ipc::Role;
use serde_json::json;
use support::PASSWORD;

fn fake_tools(dir: &std::path::Path) -> std::path::PathBuf {
    let bin = dir.join("bin");
    std::fs::create_dir_all(&bin).unwrap();
    let board = dir.join("board");
    let log = dir.join("args");
    let write = |name: &str, body: String| {
        let p = bin.join(name);
        std::fs::write(&p, body).unwrap();
        std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o755)).unwrap();
    };
    write(
        "wl-copy",
        format!(
            "#!/bin/sh\necho \"$@\" >> '{log}'\nif [ \"$1\" = --clear ]; then : > '{board}'; else cat > '{board}'; fi\n",
            log = log.display(),
            board = board.display()
        ),
    );
    write("wl-paste", format!("#!/bin/sh\ncat '{}' 2>/dev/null\n", board.display()));
    board
}

#[tokio::test]
async fn copy_marks_sensitive_and_clears_only_its_own_secret() {
    let s = support::start().await;
    let new = support::register(&s, "eu@exemplo.com").await;
    let vault = new.personal_vault.vault_id.clone();
    let dir = tempfile::tempdir().unwrap();
    let board = fake_tools(dir.path());
    // SAFETY: este binário de teste tem um teste só; o ambiente é ajustado antes de tudo.
    unsafe {
        std::env::set_var("PATH", format!("{}:{}", dir.path().join("bin").display(), std::env::var("PATH").unwrap()));
        std::env::set_var("WAYLAND_DISPLAY", "wayland-teste");
    }

    let socket = dir.path().join("rt/daemon.sock");
    let daemon = Daemon::new(dir.path().join("data"));
    tokio::spawn(server::serve(server::bind(&socket).unwrap(), daemon.clone()));
    let mut c = Client::connect(&socket, Role::Gui, "gui").await.unwrap();
    c.call(
        "account.add",
        json!({ "server_url": s.url, "email": "eu@exemplo.com", "password": PASSWORD, "secret_key": new.secret_key.to_display().to_string(), "fingerprint": s.identity.fingerprint() }),
    )
    .await
    .unwrap();
    c.call("sync", json!(null)).await.unwrap();
    {
        let mut sess = daemon.session.lock().await;
        sess.clipboard_clear = Duration::from_millis(400);
        let acc = sess.accounts.values_mut().next().unwrap();
        let item = Item::new(
            "banco".into(),
            "Banco".into(),
            ItemData::Login(Login { username: "eu".into(), password: "s3nha".into(), ..Default::default() }),
            1,
        );
        acc.store.save_item(&vault, &item, 1).unwrap();
    }

    // Copia: vai para a área de transferência marcado como sensível.
    let r = c.call("copy", json!({ "vault_id": vault, "item_id": "banco", "field": "password" })).await.unwrap();
    assert_eq!(r["copied"], json!("password"));
    assert_eq!(std::fs::read_to_string(&board).unwrap(), "s3nha");
    assert!(std::fs::read_to_string(dir.path().join("args")).unwrap().contains("--sensitive"));
    tokio::time::sleep(Duration::from_millis(800)).await;
    assert_eq!(std::fs::read_to_string(&board).unwrap(), "", "limpo depois do tempo");

    // O usuário copiou outra coisa antes do tempo: não é apagada.
    c.call("copy", json!({ "vault_id": vault, "item_id": "banco", "field": "username" })).await.unwrap();
    std::fs::write(&board, "outra coisa").unwrap();
    tokio::time::sleep(Duration::from_millis(800)).await;
    assert_eq!(std::fs::read_to_string(&board).unwrap(), "outra coisa");

    // Sem Wayland: erro claro, sem degradar em silêncio.
    unsafe { std::env::remove_var("WAYLAND_DISPLAY") };
    let err = c.call("copy", json!({ "vault_id": vault, "item_id": "banco" })).await.unwrap_err();
    assert!(err.to_string().contains("WAYLAND_DISPLAY"), "{err}");
}
