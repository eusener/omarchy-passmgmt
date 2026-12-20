//! O critério de sucesso da change: o celular edita um login sem rede, o
//! desktop edita outro campo do mesmo login, o celular volta à rede e os dois
//! lados terminam com as duas mudanças. Os dois também mudam o título: nesse
//! campo um lado perde, e a versão perdedora fica no histórico.
//!
//! O celular fala com o servidor por um proxy TCP que o teste desliga e religa
//! (o "modo avião"); o desktop fala direto.

mod common;

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use common::{Phone, core_login, desktop, eventually, kit};
use omapasswd_core::vault::item::ItemData as CoreData;
use omapasswd_ffi::{ItemData, SyncStatus};
use omapasswd_test_support::{self as support, PASSWORD};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::watch;

/// Proxy TCP para o servidor de teste, com chave de rede.
struct Airplane {
    url: String,
    online: Arc<AtomicBool>,
    cut: watch::Sender<u64>,
}

impl Airplane {
    async fn start(server_url: &str) -> Self {
        let target = server_url.trim_start_matches("https://").replace("localhost", "127.0.0.1");
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("https://localhost:{}", listener.local_addr().unwrap().port());
        let online = Arc::new(AtomicBool::new(true));
        let (cut, _) = watch::channel(0u64);
        let (on, tx) = (online.clone(), cut.clone());
        tokio::spawn(async move {
            loop {
                let (mut inbound, _) = listener.accept().await.unwrap();
                if !on.load(Ordering::SeqCst) {
                    continue; // fecha na hora: sem rede
                }
                let target = target.clone();
                let mut cut = tx.subscribe();
                tokio::spawn(async move {
                    let Ok(mut outbound) = TcpStream::connect(&target).await else { return };
                    tokio::select! {
                        _ = tokio::io::copy_bidirectional(&mut inbound, &mut outbound) => {}
                        _ = cut.changed() => {}
                    }
                });
            }
        });
        Self { url, online, cut }
    }

    /// Modo avião: recusa conexões novas e derruba as abertas (inclusive a dos avisos).
    fn off(&self) {
        self.online.store(false, Ordering::SeqCst);
        self.cut.send_modify(|n| *n += 1);
    }

    fn on(&self) {
        self.online.store(true, Ordering::SeqCst);
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn edicao_offline_no_celular_e_no_desktop_converge_campo_a_campo() {
    let s = support::start().await;
    let new = support::register(&s, "merge@exemplo.com").await;
    let sk = new.secret_key.to_display().to_string();
    let (_dd, mut desk) = desktop(&s, "merge@exemplo.com", &sk).await;
    let vault = desk.store.vault_ids()[0].clone();
    let item = desk.save_item(&vault, core_login("Banco", "senha-antiga")).unwrap();
    desk.sync().await.unwrap();

    // O celular entra pelo proxy e recebe o login.
    let net = Airplane::start(&s.url).await;
    let p = Phone::new();
    let fp = p.client.probe_server(net.url.clone()).await.unwrap();
    let mut req = kit(&s, "merge@exemplo.com", &sk, PASSWORD, Some(fp));
    req.server_url = net.url.clone();
    p.client.clone().enter(req).await.unwrap();
    eventually(10, "primeiro sync", || async { p.events.saw(SyncStatus::Idle) }).await;
    let original = p.client.get_item(vault.clone(), item.id.clone()).await.unwrap();

    // Sem rede, o celular troca a senha: fica na fila, e o estado é offline.
    net.off();
    let mut edit = original.clone();
    let ItemData::Login { password, .. } = &mut edit.data else { panic!() };
    *password = "senha-nova-do-celular".into();
    edit.title = "Banco (celular)".into();
    let saved = p.client.save_item(edit).await.unwrap();
    assert!(saved.pending, "alterado e ainda não enviado");
    eventually(10, "estado offline", || async { p.events.saw(SyncStatus::Offline) }).await;
    assert_eq!(p.client.sync_now().await.unwrap().status, SyncStatus::Offline);
    assert!(p.client.get_item(vault.clone(), item.id.clone()).await.unwrap().pending);
    assert_eq!(p.client.pending_changes().await.unwrap(), 1, "\"Sair da conta\" avisaria de 1 alteração");

    // Enquanto isso, o desktop muda as notas do mesmo login.
    let mut theirs = desk.store.get_item(&vault, &item.id).unwrap();
    theirs.notes = "agência 1234".into();
    theirs.title = "Banco (desktop)".into();
    desk.save_item(&vault, theirs).unwrap();
    desk.sync().await.unwrap();

    // A rede volta: o celular envia, recebe e junta campo a campo.
    net.on();
    let state = p.client.sync_now().await.unwrap();
    assert_eq!(state.status, SyncStatus::Idle, "{state:?}");
    let mine = p.client.get_item(vault.clone(), item.id.clone()).await.unwrap();
    assert!(!mine.pending);
    assert_eq!(p.client.pending_changes().await.unwrap(), 0);
    assert_eq!(mine.notes, "agência 1234");
    let ItemData::Login { password, username, .. } = &mine.data else { panic!() };
    assert_eq!((password.as_str(), username.as_str()), ("senha-nova-do-celular", "ana"));

    // O desktop vê o mesmo.
    desk.sync().await.unwrap();
    let there = desk.store.get_item(&vault, &item.id).unwrap();
    assert_eq!(there.notes, "agência 1234");
    let CoreData::Login(l) = &there.data else { panic!() };
    assert_eq!(l.password, "senha-nova-do-celular");

    // No título, a edição mais nova (a do desktop) ganha; a do celular fica
    // no histórico, marcada como conflito, e o item avisa que houve conflito.
    assert_eq!(mine.title, "Banco (desktop)");
    assert!(mine.conflict_resolved);
    assert_eq!(there.title, "Banco (desktop)");
    assert!(there.conflict_resolved);
    let history = p.client.item_history(vault.clone(), item.id.clone()).await.unwrap();
    let lost = history.iter().find(|r| r.conflict).unwrap_or_else(|| {
        panic!("{:?}", history.iter().map(|r| (r.rev, r.conflict, r.item.title.clone())).collect::<Vec<_>>())
    });
    assert_eq!(lost.item.title, "Banco (celular)");

    // Restaurar a versão perdedora vira uma edição nova, que chega ao desktop.
    p.client.restore_revision(vault.clone(), item.id.clone(), lost.rev).await.unwrap();
    p.client.sync_now().await.unwrap();
    desk.sync().await.unwrap();
    assert_eq!(desk.store.get_item(&vault, &item.id).unwrap().title, "Banco (celular)");
    tokio::time::sleep(Duration::from_millis(100)).await;
}
