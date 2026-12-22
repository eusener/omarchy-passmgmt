//! O laço de sync do FFI: sync ao destravar, avisos do servidor, alteração
//! local, cancelamento ao travar, aparelho revogado, versão mínima e
//! desbloqueio trocado em outro dispositivo.

mod common;

use std::time::Duration;

use common::{Phone, core_login, desktop, enter_kit, eventually};
use omapasswd_core::app::devices;
use omapasswd_ffi::{ItemData, ItemRecord, LockReason, SyncStatus};
use omapasswd_test_support::{self as support, PASSWORD};

fn note(vault_id: &str, title: &str) -> ItemRecord {
    ItemRecord {
        vault_id: vault_id.into(),
        id: String::new(),
        title: title.into(),
        notes: String::new(),
        favorite: false,
        tags: vec![],
        fields: vec![],
        attachments: vec![],
        created_at: 0,
        updated_at: 0,
        conflict_resolved: false,
        pending: false,
        data: ItemData::SecureNote,
    }
}

async fn has(p: &Phone, query: &str) -> bool {
    p.client.list_items(None, query.into(), vec![]).await.map(|l| !l.is_empty()).unwrap_or(false)
}

#[tokio::test(flavor = "multi_thread")]
async fn sync_ao_destravar_avisos_do_servidor_e_cancelamento_ao_travar() {
    let s = support::start().await;
    let new = support::register(&s, "laco@exemplo.com").await;
    let sk = new.secret_key.to_display().to_string();
    let (_dd, mut desk) = desktop(&s, "laco@exemplo.com", &sk).await;
    let vault = desk.store.vault_ids()[0].clone();
    desk.save_item(&vault, core_login("Antes de entrar", "x")).unwrap();
    desk.sync().await.unwrap();

    // Entrar destrava e já sincroniza.
    let p = Phone::new();
    enter_kit(&p, &s, "laco@exemplo.com", &sk).await;
    assert!(p.client.sync_loop_running());
    eventually(10, "primeiro sync", || async { p.events.saw(SyncStatus::Idle) }).await;
    assert!(has(&p, "antes").await);
    assert!(p.client.sync_state().await.last_sync_at.is_some());

    // O desktop muda algo: o aviso do servidor chega antes da consulta de 5 min.
    tokio::time::sleep(Duration::from_millis(500)).await;
    desk.save_item(&vault, core_login("Do desktop", "x")).unwrap();
    desk.sync().await.unwrap();
    eventually(15, "aviso do servidor", || has(&p, "desktop")).await;

    // Uma alteração no celular sobe sozinha.
    p.client.save_item(note(&vault, "Do celular")).await.unwrap();
    let until = std::time::Instant::now() + Duration::from_secs(15);
    loop {
        desk.sync().await.unwrap();
        if desk.store.list_items(&vault).unwrap().iter().any(|i| i.title == "Do celular") {
            break;
        }
        assert!(std::time::Instant::now() < until, "a alteração local não subiu");
        tokio::time::sleep(Duration::from_millis(200)).await;
    }

    // Travar cancela o laço: nada mais sincroniza.
    p.client.lock().await;
    assert!(!p.client.sync_loop_running());
    let n = p.events.len();
    desk.save_item(&vault, core_login("Com o celular travado", "x")).unwrap();
    desk.sync().await.unwrap();
    tokio::time::sleep(Duration::from_millis(1500)).await;
    assert!(!p.events.since(n).contains(&SyncStatus::Syncing), "{:?}", p.events.since(n));

    // Destravar volta a sincronizar na hora.
    p.client.clone().unlock(PASSWORD.into()).await.unwrap();
    assert!(p.client.sync_loop_running());
    eventually(10, "sync ao destravar", || has(&p, "travado")).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn celular_revogado_para_e_nao_envia_a_fila() {
    let s = support::start().await;
    let new = support::register(&s, "rev@exemplo.com").await;
    let sk = new.secret_key.to_display().to_string();
    let (_dd, mut desk) = desktop(&s, "rev@exemplo.com", &sk).await;
    let vault = desk.store.vault_ids()[0].clone();
    let p = Phone::new();
    enter_kit(&p, &s, "rev@exemplo.com", &sk).await;
    eventually(10, "primeiro sync", || async { p.events.saw(SyncStatus::Idle) }).await;
    let phone_id = p.client.account().unwrap().unwrap().device_id;
    assert!(!p.client.account().unwrap().unwrap().revoked);

    devices::revoke(&desk.ctx().unwrap(), &phone_id, false).await.unwrap();
    p.client.save_item(note(&vault, "Na fila")).await.unwrap();
    eventually(10, "aviso de revogado", || async { p.events.saw(SyncStatus::Revoked) }).await;
    eventually(5, "o laço para", || async { !p.client.sync_loop_running() }).await;
    assert!(p.client.account().unwrap().unwrap().revoked);
    desk.sync().await.unwrap();
    assert!(!desk.store.list_items(&vault).unwrap().iter().any(|i| i.title == "Na fila"), "a fila não subiu");

    // Reaberto, o app não tenta mais o servidor.
    let mut p = p;
    p.reopen();
    p.client.clone().unlock(PASSWORD.into()).await.unwrap();
    assert_eq!(p.client.sync_now().await.unwrap().status, SyncStatus::Revoked);
    assert_eq!(p.client.sync_state().await.status, SyncStatus::Revoked);
    eventually(5, "o laço para", || async { !p.client.sync_loop_running() }).await;
    p.client.sign_out().await.unwrap();
    assert_eq!(p.client.account().unwrap(), None);
}

#[tokio::test(flavor = "multi_thread")]
async fn servidor_exige_versao_mais_nova() {
    let s = support::start_requiring_client("99.0.0").await;
    let new = support::register(&s, "velho@exemplo.com").await;
    let p = Phone::new();
    enter_kit(&p, &s, "velho@exemplo.com", new.secret_key.to_display().as_ref()).await;
    eventually(10, "aviso de versão", || async { p.events.saw(SyncStatus::UpgradeRequired) }).await;
    let state = p.client.sync_now().await.unwrap();
    assert_eq!(state.status, SyncStatus::UpgradeRequired);
    assert_eq!(state.message.as_deref(), Some("99.0.0"));
    eventually(5, "o laço para", || async { !p.client.sync_loop_running() }).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn desbloqueio_trocado_em_outro_dispositivo_trava_e_desliga_a_biometria() {
    use omapasswd_core::crypto::account::{PASSWORD_METHOD, rotate_account_key, sign_key_record};
    use omapasswd_core::crypto::kdf::{self, SecretKey};

    let s = support::start().await;
    let new = support::register(&s, "chave@exemplo.com").await;
    let sk = new.secret_key.to_display().to_string();
    let (_dd, desk) = desktop(&s, "chave@exemplo.com", &sk).await;
    let p = Phone::new();
    enter_kit(&p, &s, "chave@exemplo.com", &sk).await;
    eventually(10, "primeiro sync", || async { p.events.saw(SyncStatus::Idle) }).await;
    p.client.enable_biometric(PASSWORD.into()).await.unwrap();

    let record = desk.device.key_record.clone();
    let derived = kdf::derive(
        &secrecy::SecretString::from(PASSWORD),
        &SecretKey::parse(&sk).unwrap(),
        &record.kdf_salt,
        &record.kdf_params,
        record.account_id.as_bytes(),
    )
    .unwrap();
    let (next, _) = rotate_account_key(&record, &desk.unlocked, &[(PASSWORD_METHOD, &derived.auk)]).unwrap();
    let bytes = serde_json::to_vec(&next).unwrap();
    let signature = sign_key_record(&bytes, &desk.unlocked.private.sign).unwrap();
    let (client, token) = desk.ctx().unwrap().client().await.unwrap();
    client
        .http()
        .post(client.url("/v1/account/key-record"))
        .bearer_auth(&token)
        .json(&omapasswd_proto::api::KeyRecordUpdate { key_record: bytes, signature })
        .send()
        .await
        .unwrap()
        .error_for_status()
        .unwrap();

    assert_eq!(p.client.sync_now().await.unwrap().status, SyncStatus::Locked);
    assert!(!p.client.is_unlocked().await);
    assert_eq!(p.events.locks.lock().unwrap().as_slice(), [LockReason::UnlockChanged]);
    assert!(!p.client.biometric_status().unwrap().enabled);
    p.client.clone().unlock(PASSWORD.into()).await.unwrap();
}

/// Repassa as conexões para o servidor; com `hang` ligado, aceita e fica
/// mudo, como um servidor fora do ar atrás de um balanceador.
async fn proxy(target: &str, hang: std::sync::Arc<std::sync::atomic::AtomicBool>) -> String {
    use std::sync::atomic::Ordering;
    let port = target.rsplit_once(':').unwrap().1.to_owned();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move {
        loop {
            let (mut inbound, _) = listener.accept().await.unwrap();
            let (hang, port) = (hang.clone(), port.clone());
            tokio::spawn(async move {
                if hang.load(Ordering::SeqCst) {
                    tokio::time::sleep(Duration::from_secs(120)).await;
                    return;
                }
                let mut outbound = tokio::net::TcpStream::connect(format!("127.0.0.1:{port}")).await.unwrap();
                let _ = tokio::io::copy_bidirectional(&mut inbound, &mut outbound).await;
            });
        }
    });
    format!("https://localhost:{}", addr.port())
}

#[tokio::test(flavor = "multi_thread")]
async fn servidor_mudo_nao_segura_o_cofre_depois_de_destravar() {
    use std::sync::atomic::{AtomicBool, Ordering};
    let s = support::start().await;
    let new = support::register(&s, "mudo@exemplo.com").await;
    let sk = new.secret_key.to_display().to_string();
    let hang = std::sync::Arc::new(AtomicBool::new(false));
    let url = proxy(&s.url, hang.clone()).await;

    let p = Phone::new();
    let fp = p.client.probe_server(url.clone()).await.unwrap();
    let mut req = common::kit(&s, "mudo@exemplo.com", &sk, PASSWORD, Some(fp));
    req.server_url = url;
    p.client.clone().enter(req).await.unwrap();
    eventually(10, "primeiro sync", || async { p.events.saw(SyncStatus::Idle) }).await;
    p.client.lock().await;

    // O servidor para de responder. Destravar começa um sync que fica
    // esperando a conexão, mas o cofre abre e lista na hora.
    hang.store(true, Ordering::SeqCst);
    let n = p.events.len();
    p.client.clone().unlock(PASSWORD.into()).await.unwrap();
    eventually(5, "sync começou", || async { p.events.since(n).contains(&SyncStatus::Syncing) }).await;
    let started = std::time::Instant::now();
    let vaults = p.client.vaults().await.unwrap();
    p.client.list_items(None, String::new(), vec![]).await.unwrap();
    assert!(!vaults.is_empty());
    assert!(started.elapsed() < Duration::from_secs(1), "o cofre esperou o sync: {:?}", started.elapsed());
    assert!(!p.events.since(n).contains(&SyncStatus::Offline), "a conexão desistiu cedo demais para provar algo");

    // Travar no meio da conexão também não espera.
    let started = std::time::Instant::now();
    p.client.lock().await;
    assert!(started.elapsed() < Duration::from_secs(1));
}

/// Repassa as conexões enquanto há "rede"; sem ela, derruba as abertas e
/// recusa as novas, como um celular em modo avião.
async fn network(target: &str, online: tokio::sync::watch::Receiver<bool>) -> String {
    let port = target.rsplit_once(':').unwrap().1.to_owned();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move {
        loop {
            let (mut inbound, _) = listener.accept().await.unwrap();
            let (mut online, port) = (online.clone(), port.clone());
            tokio::spawn(async move {
                if !*online.borrow_and_update() {
                    return;
                }
                let mut outbound = tokio::net::TcpStream::connect(format!("127.0.0.1:{port}")).await.unwrap();
                tokio::select! {
                    _ = tokio::io::copy_bidirectional(&mut inbound, &mut outbound) => {}
                    _ = online.wait_for(|on| !on) => {}
                }
            });
        }
    });
    format!("https://localhost:{}", addr.port())
}

async fn in_trash(p: &Phone, title: &str) -> bool {
    p.client.trash().await.unwrap().iter().any(|t| t.item.title == title)
}

fn on_desk(desk: &omapasswd_core::app::OpenAccount, vault: &str, title: &str) -> bool {
    desk.store.list_items(vault).unwrap().iter().any(|i| i.title == title)
}

/// Um item do desktop, já no celular.
async fn shared_item(desk: &mut omapasswd_core::app::OpenAccount, p: &Phone, vault: &str, title: &str) -> String {
    let id = desk.save_item(vault, core_login(title, "x")).unwrap().id.clone();
    desk.sync().await.unwrap();
    assert_eq!(p.client.sync_now().await.unwrap().status, SyncStatus::Idle);
    assert!(has(p, title).await, "o item não chegou ao celular");
    id
}

#[tokio::test(flavor = "multi_thread")]
async fn apagar_no_desktop_some_do_celular_aberto_e_restaurar_volta() {
    let s = support::start().await;
    let new = support::register(&s, "apagar@exemplo.com").await;
    let sk = new.secret_key.to_display().to_string();
    let (_dd, mut desk) = desktop(&s, "apagar@exemplo.com", &sk).await;
    let vault = desk.store.vault_ids()[0].clone();
    let p = Phone::new();
    enter_kit(&p, &s, "apagar@exemplo.com", &sk).await;
    let id = shared_item(&mut desk, &p, &vault, "Aviso").await;
    tokio::time::sleep(Duration::from_millis(500)).await;

    desk.trash_item(&vault, &id).unwrap();
    desk.sync().await.unwrap();
    eventually(10, "a exclusão chega ao app aberto", || async { !has(&p, "aviso").await }).await;
    assert!(in_trash(&p, "Aviso").await);

    // Restaurado no desktop, volta ao celular.
    desk.restore_item(&vault, &id).unwrap();
    desk.sync().await.unwrap();
    eventually(10, "a restauração chega ao celular", || has(&p, "aviso")).await;
    assert!(!in_trash(&p, "Aviso").await);

    // Apagado no celular e restaurado nele: o desktop acompanha.
    p.client.delete_item(vault.clone(), id.clone()).await.unwrap();
    p.client.sync_now().await.unwrap();
    desk.sync().await.unwrap();
    assert!(!on_desk(&desk, &vault, "Aviso"));
    assert_eq!(desk.store.trash(&vault).unwrap().len(), 1);
    p.client.restore_item(vault.clone(), id).await.unwrap();
    p.client.sync_now().await.unwrap();
    desk.sync().await.unwrap();
    assert!(on_desk(&desk, &vault, "Aviso"));
}

#[tokio::test(flavor = "multi_thread")]
async fn apagar_com_o_celular_travado() {
    let s = support::start().await;
    let new = support::register(&s, "travado@exemplo.com").await;
    let sk = new.secret_key.to_display().to_string();
    let (_dd, mut desk) = desktop(&s, "travado@exemplo.com", &sk).await;
    let vault = desk.store.vault_ids()[0].clone();
    let p = Phone::new();
    enter_kit(&p, &s, "travado@exemplo.com", &sk).await;
    let id = shared_item(&mut desk, &p, &vault, "Aviso").await;

    p.client.lock().await;
    desk.trash_item(&vault, &id).unwrap();
    desk.sync().await.unwrap();
    p.client.clone().unlock(PASSWORD.into()).await.unwrap();
    assert_eq!(p.client.sync_now().await.unwrap().status, SyncStatus::Idle);
    assert!(!has(&p, "aviso").await, "a exclusão se perdeu");
    assert!(in_trash(&p, "Aviso").await);
}

#[tokio::test(flavor = "multi_thread")]
async fn mover_de_cofre_no_desktop_tira_do_cofre_de_origem_no_celular() {
    let s = support::start().await;
    let new = support::register(&s, "mover@exemplo.com").await;
    let sk = new.secret_key.to_display().to_string();
    let (_dd, mut desk) = desktop(&s, "mover@exemplo.com", &sk).await;
    let vault = desk.store.vault_ids()[0].clone();
    let other = omapasswd_core::app::sharing::create_vault(&mut desk, "Trabalho").await.unwrap();
    let p = Phone::new();
    enter_kit(&p, &s, "mover@exemplo.com", &sk).await;
    let id = shared_item(&mut desk, &p, &vault, "Aviso").await;

    desk.store.move_item(&vault, &other, &id, 50).unwrap();
    desk.sync().await.unwrap();
    assert_eq!(p.client.sync_now().await.unwrap().status, SyncStatus::Idle);
    let vaults: Vec<_> =
        p.client.list_items(None, "aviso".into(), vec![]).await.unwrap().into_iter().map(|i| i.vault_id).collect();
    assert_eq!(vaults, [other]);
}

#[tokio::test(flavor = "multi_thread")]
async fn apagar_num_lado_e_editar_ou_apagar_no_outro_sem_rede() {
    let s = support::start().await;
    let new = support::register(&s, "semrede@exemplo.com").await;
    let sk = new.secret_key.to_display().to_string();
    let (_dd, mut desk) = desktop(&s, "semrede@exemplo.com", &sk).await;
    let vault = desk.store.vault_ids()[0].clone();
    let (net, online) = tokio::sync::watch::channel(true);
    let url = network(&s.url, online).await;
    let p = Phone::new();
    let fp = p.client.probe_server(url.clone()).await.unwrap();
    let mut req = common::kit(&s, "semrede@exemplo.com", &sk, PASSWORD, Some(fp));
    req.server_url = url;
    p.client.clone().enter(req).await.unwrap();
    let edited = shared_item(&mut desk, &p, &vault, "Editada").await;
    let both = shared_item(&mut desk, &p, &vault, "Dois lados").await;

    net.send(false).unwrap();
    let mut record = p.client.get_item(vault.clone(), edited.clone()).await.unwrap();
    record.notes = "do celular".into();
    p.client.save_item(record).await.unwrap();
    p.client.delete_item(vault.clone(), both.clone()).await.unwrap();
    assert_eq!(p.client.sync_now().await.unwrap().status, SyncStatus::Offline);
    desk.trash_item(&vault, &edited).unwrap();
    desk.trash_item(&vault, &both).unwrap();
    desk.sync().await.unwrap();

    net.send(true).unwrap();
    assert_eq!(p.client.sync_now().await.unwrap().status, SyncStatus::Idle);
    desk.sync().await.unwrap();
    p.client.sync_now().await.unwrap();

    // A edição vence a exclusão, nos dois lados.
    assert_eq!(p.client.get_item(vault.clone(), edited.clone()).await.unwrap().notes, "do celular");
    assert_eq!(desk.store.get_item(&vault, &edited).unwrap().notes, "do celular");
    // Apagado nos dois, fica apagado nos dois.
    assert!(!has(&p, "dois lados").await && in_trash(&p, "Dois lados").await);
    assert!(!on_desk(&desk, &vault, "Dois lados"));
    assert_eq!(desk.store.trash(&vault).unwrap().len(), 1);
}
