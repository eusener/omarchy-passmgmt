//! Cofres, itens, busca, 2FA, lixeira, anexos, chaves SSH e gerador pelo FFI.

mod common;

use std::io::{Seek, Write};
use std::os::fd::IntoRawFd;

use common::{Phone, enter_kit};
use omapasswd_ffi::{
    CardData, CustomFieldRecord, FfiError, FieldKind, IconSymbol, IdentityData, ItemData, ItemKind, ItemRecord,
    LoginUrlRecord, PassphraseOptions, PasswordOptions, WifiSecurity, generate_passphrase, generate_password,
    item_icon, parse_totp, password_strength, totp_code,
};
use omapasswd_test_support as support;

const TOTP: &str = "otpauth://totp/Banco:ana?secret=JBSWY3DPEHPK3PXP&issuer=Banco";

fn new_item(vault_id: &str, title: &str, data: ItemData) -> ItemRecord {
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
        data,
    }
}

fn login(username: &str, password: &str, totp: Option<&str>) -> ItemData {
    ItemData::Login {
        username: username.into(),
        password: password.into(),
        urls: vec![LoginUrlRecord { url: "https://banco.exemplo".into(), exact_host: false, allow_http: false }],
        totp: totp.map(str::to_owned),
        recovery_codes: vec![],
    }
}

/// Um arquivo temporário com o conteúdo, como descritor destacado.
fn fd_with(bytes: &[u8]) -> i32 {
    let mut f = tempfile::tempfile().unwrap();
    f.write_all(bytes).unwrap();
    f.rewind().unwrap();
    f.into_raw_fd()
}

async fn phone(email: &str) -> (support::TestServer, Phone, String) {
    let s = support::start().await;
    let new = support::register(&s, email).await;
    let p = Phone::new();
    enter_kit(&p, &s, email, new.secret_key.to_display().as_ref()).await;
    assert_eq!(p.client.sync_now().await.unwrap().status, omapasswd_ffi::SyncStatus::Idle);
    let vault = p.client.vaults().await.unwrap()[0].vault_id.clone();
    (s, p, vault)
}

#[tokio::test]
async fn cofres_itens_busca_filtros_2fa_e_lixeira() {
    let (_s, p, vault) = phone("itens@exemplo.com").await;
    let c = &p.client;

    let vaults = c.vaults().await.unwrap();
    assert_eq!(vaults.len(), 1);
    assert!(!vaults[0].shared && !vaults[0].read_only);
    assert_eq!(vaults[0].item_count, 0);

    // Login com 2FA e campo extra.
    let mut item = new_item(&vault, "Banco do Brasil", login("ana", "s3nh4-f0rte-do-banco", Some(TOTP)));
    item.fields.push(CustomFieldRecord {
        id: String::new(),
        label: "Agência".into(),
        kind: FieldKind::Text,
        value: "1234".into(),
    });
    item.tags = vec!["finanças".into()];
    let banco = c.save_item(item).await.unwrap();
    assert!(!banco.id.is_empty() && banco.created_at > 0);
    assert!(!banco.fields[0].id.is_empty(), "o campo novo ganha id");
    assert!(*p.events.items_changed.lock().unwrap() >= 1);
    assert_eq!(c.get_item(vault.clone(), banco.id.clone()).await.unwrap(), banco);

    let card =
        CardData { holder: "ANA".into(), number: "4111111111111111".into(), cvv: "123".into(), ..Default::default() };
    c.save_item(new_item(&vault, "Cartão", ItemData::Card { card })).await.unwrap();
    let identity = IdentityData { full_name: "Ana Souza".into(), cpf: "529.982.247-25".into(), ..Default::default() };
    c.save_item(new_item(&vault, "Documentos", ItemData::Identity { identity })).await.unwrap();
    let wifi = ItemData::WifiNetwork {
        ssid: "Casa".into(),
        security: WifiSecurity::WpaPsk,
        password: "wifi-de-casa".into(),
        hidden: false,
    };
    c.save_item(new_item(&vault, "Wi-Fi de casa", wifi)).await.unwrap();
    c.save_item(new_item(&vault, "Anotação", ItemData::SecureNote)).await.unwrap();
    assert!(matches!(
        c.save_item(new_item(&vault, "Passkey", ItemData::Passkey { rp_id: "x".into(), user_name: "y".into() })).await,
        Err(FfiError::Invalid { .. })
    ));

    // Lista, busca e filtro por tipo.
    assert_eq!(c.list_items(Some(vault.clone()), String::new(), vec![]).await.unwrap().len(), 5);
    assert_eq!(c.vaults().await.unwrap()[0].item_count, 5);
    let hits = c.list_items(Some(vault.clone()), "banco".into(), vec![]).await.unwrap();
    assert_eq!(hits.iter().map(|h| h.title.as_str()).collect::<Vec<_>>(), ["Banco do Brasil"]);
    assert!(hits[0].has_totp);
    assert_eq!(hits[0].detail, "ana");
    assert_eq!(hits[0].main_field.as_deref(), Some("password"));
    let cards = c.list_items(None, String::new(), vec![ItemKind::Card]).await.unwrap();
    assert_eq!(cards.len(), 1);
    assert!(cards[0].detail.ends_with("1111") && !cards[0].detail.contains("4111"), "{}", cards[0].detail);
    assert_eq!(cards[0].main_field.as_deref(), Some("number"));
    let wifis = c.list_items(None, String::new(), vec![ItemKind::WifiNetwork, ItemKind::Identity]).await.unwrap();
    assert_eq!(wifis.len(), 2);
    assert!(c.list_items(Some("outro".into()), String::new(), vec![]).await.unwrap().is_empty());

    // Cópia e 2FA.
    assert_eq!(c.field(vault.clone(), banco.id.clone(), "password".into()).await.unwrap(), "s3nh4-f0rte-do-banco");
    assert_eq!(c.field(vault.clone(), banco.id.clone(), "Agência".into()).await.unwrap(), "1234");
    let code = c.totp(vault.clone(), banco.id.clone()).await.unwrap();
    assert_eq!((code.code.len(), code.period_secs), (6, 30));
    assert!((1..=30).contains(&code.remaining_secs));
    assert!(!code.clock_warning);
    assert_eq!(c.field(vault.clone(), banco.id.clone(), "totp".into()).await.unwrap(), code.code);
    let note = c.list_items(None, "anotação".into(), vec![]).await.unwrap()[0].id.clone();
    assert!(matches!(c.totp(vault.clone(), note).await, Err(FfiError::NotFound { .. })));
    let info = parse_totp(TOTP.into()).unwrap();
    assert_eq!((info.issuer.as_deref(), info.account.as_deref()), (Some("Banco"), Some("ana")));
    assert!(parse_totp("não é 2FA".into()).is_err());
    // O código de um segredo ainda não salvo é o mesmo do item que o guarda.
    let loose = totp_code(TOTP.into()).unwrap();
    assert_eq!((loose.code.len(), loose.period_secs, loose.clock_warning), (6, 30, false));
    assert!(totp_code("não é 2FA".into()).is_err());

    // Editar mantém o que não mudou.
    let mut edit = banco.clone();
    edit.data = login("ana.souza", "s3nh4-f0rte-do-banco", Some(TOTP));
    edit.favorite = true;
    let edited = c.save_item(edit).await.unwrap();
    assert_eq!((edited.id.as_str(), edited.created_at), (banco.id.as_str(), banco.created_at));
    assert_eq!(edited.fields, banco.fields);
    assert!(edited.favorite && edited.updated_at >= banco.updated_at);
    let mut ghost = banco.clone();
    ghost.id = "nao-existe".into();
    assert!(matches!(c.save_item(ghost).await, Err(FfiError::NotFound { .. })));

    // Apagar, desfazer e lixeira.
    c.delete_item(vault.clone(), banco.id.clone()).await.unwrap();
    assert!(c.list_items(None, "banco".into(), vec![]).await.unwrap().is_empty());
    let trash = c.trash().await.unwrap();
    assert_eq!(trash.len(), 1);
    assert!(trash[0].deleted_at > 0 && trash[0].item.id == banco.id);
    c.restore_item(vault.clone(), banco.id.clone()).await.unwrap();
    assert_eq!(c.list_items(None, "banco".into(), vec![]).await.unwrap().len(), 1);
    assert!(c.trash().await.unwrap().is_empty());

    // Travado, nada abre.
    c.lock().await;
    assert!(matches!(c.vaults().await, Err(FfiError::Locked)));
    assert!(matches!(c.get_item(vault, banco.id).await, Err(FfiError::Locked)));
}

#[tokio::test]
async fn anexos_por_descritor_e_chaves_ssh() {
    let (_s, p, vault) = phone("anexos@exemplo.com").await;
    let c = &p.client;
    let item = c.save_item(new_item(&vault, "RG", ItemData::SecureNote)).await.unwrap();

    let pdf = b"%PDF-1.7 conteudo de teste".repeat(1000);
    let a = c.add_attachment(vault.clone(), item.id.clone(), "rg.pdf".into(), fd_with(&pdf)).await.unwrap();
    assert_eq!((a.file_name.as_str(), a.mime_type.as_str(), a.size), ("rg.pdf", "application/pdf", pdf.len() as u64));
    assert_eq!(c.get_item(vault.clone(), item.id.clone()).await.unwrap().attachments, vec![a.clone()]);

    let mut out = tempfile::NamedTempFile::new().unwrap();
    let fd = out.reopen().unwrap().into_raw_fd();
    c.save_attachment(vault.clone(), item.id.clone(), a.id.clone(), fd).await.unwrap();
    assert_eq!(std::fs::read(out.path()).unwrap(), pdf);
    out.flush().unwrap();

    // Acima de 50 MB, recusado (arquivo esparso, nada é gravado de fato).
    let big = tempfile::tempfile().unwrap();
    big.set_len(50 * 1024 * 1024 + 1).unwrap();
    assert!(matches!(
        c.add_attachment(vault.clone(), item.id.clone(), "grande.bin".into(), big.into_raw_fd()).await,
        Err(FfiError::Invalid { .. })
    ));
    assert!(matches!(
        c.add_attachment(vault.clone(), item.id.clone(), "x".into(), -1).await,
        Err(FfiError::Invalid { .. })
    ));

    c.remove_attachment(vault.clone(), item.id.clone(), a.id.clone()).await.unwrap();
    assert!(c.get_item(vault.clone(), item.id.clone()).await.unwrap().attachments.is_empty());
    assert!(matches!(c.remove_attachment(vault.clone(), item.id.clone(), a.id).await, Err(FfiError::NotFound { .. })));

    // Chave SSH gerada (Ed25519) e importada com senha.
    let key = c.create_ssh_key(vault.clone(), None, "ana@celular".into()).await.unwrap();
    assert_eq!(key.title, "ana@celular");
    let ItemData::SshKey { public_key, fingerprint, .. } = &key.data else { panic!("{:?}", key.data) };
    assert!(public_key.starts_with("ssh-ed25519 ") && fingerprint.starts_with("SHA256:"));
    let ssh = c.list_items(None, String::new(), vec![ItemKind::SshKey]).await.unwrap();
    assert_eq!(ssh[0].main_field.as_deref(), Some("public_key"));

    let text =
        std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../core/tests/data/ssh-ed25519-encrypted"))
            .unwrap();
    assert!(matches!(
        c.import_ssh_key(vault.clone(), None, text.clone(), None).await,
        Err(FfiError::NeedsPassphrase { .. })
    ));
    assert!(matches!(
        c.import_ssh_key(vault.clone(), None, text.clone(), Some("errada".into())).await,
        Err(FfiError::WrongPassphrase { .. })
    ));
    let imported =
        c.import_ssh_key(vault.clone(), Some("Servidor".into()), text, Some("segredo".into())).await.unwrap();
    assert_eq!(imported.title, "Servidor");
    assert!(matches!(c.import_ssh_key(vault, None, "lixo".into(), None).await, Err(FfiError::Invalid { .. })));
}

#[test]
fn gerador_e_forca() {
    let pw = generate_password(PasswordOptions {
        length: 24,
        lowercase: true,
        uppercase: true,
        digits: true,
        symbols: false,
        avoid_ambiguous: true,
    })
    .unwrap();
    assert_eq!(pw.chars().count(), 24);
    assert!(pw.chars().all(char::is_alphanumeric));
    let phrase = generate_passphrase(PassphraseOptions {
        words: 4,
        separator: ".".into(),
        capitalize: false,
        include_digit: false,
    })
    .unwrap();
    assert_eq!(phrase.split('.').count(), 4);
    assert!(password_strength("abc".into(), vec![]) <= 1);
    assert_eq!(password_strength(pw, vec![]), 4);
    assert!(password_strength("anasouza2024".into(), vec!["anasouza".into()]) <= 2);
}

#[tokio::test(flavor = "multi_thread")]
async fn salvar_um_item_apagado_em_outro_dispositivo_o_traz_de_volta() {
    use omapasswd_core::vault::item::{Item, ItemData as CoreData, Login};
    let s = support::start().await;
    let new = support::register(&s, "volta@exemplo.com").await;
    let sk = new.secret_key.to_display().to_string();
    let (_dd, mut desk) = common::desktop(&s, "volta@exemplo.com", &sk).await;
    let vault = desk.store.vault_ids()[0].clone();
    // Um login, e uma nota com anexo.
    let login = desk
        .save_item(
            &vault,
            Item::new(
                String::new(),
                "Banco".into(),
                CoreData::Login(Login { username: "ana".into(), password: "x".into(), ..Default::default() }),
                0,
            ),
        )
        .unwrap()
        .id
        .clone();
    let note =
        desk.save_item(&vault, Item::new(String::new(), "Aviso".into(), CoreData::SecureNote, 0)).unwrap().id.clone();
    desk.add_attachment(&vault, &note, "a.txt", b"anexo").unwrap();
    desk.sync().await.unwrap();

    let p = Phone::new();
    enter_kit(&p, &s, "volta@exemplo.com", &sk).await;
    p.client.sync_now().await.unwrap();
    let mut edits = Vec::new();
    for id in [&login, &note] {
        edits.push(p.client.get_item(vault.clone(), id.clone()).await.unwrap());
        desk.trash_item(&vault, id).unwrap();
    }
    desk.sync().await.unwrap();
    p.client.sync_now().await.unwrap();
    for mut e in edits {
        assert!(matches!(p.client.get_item(vault.clone(), e.id.clone()).await, Err(FfiError::NotFound { .. })));
        e.notes = "editado no celular".into();
        // O que não vem do Kotlin sai do item guardado.
        e.attachments.clear();
        assert!(p.client.save_item(e).await.unwrap().pending);
    }
    assert!(p.client.trash().await.unwrap().is_empty());
    p.client.sync_now().await.unwrap();
    desk.sync().await.unwrap();
    assert!(desk.store.trash(&vault).unwrap().is_empty());
    assert_eq!(desk.store.get_item(&vault, &login).unwrap().notes, "editado no celular");
    let on_desk = desk.store.get_item(&vault, &note).unwrap();
    assert_eq!(on_desk.notes, "editado no celular");
    assert_eq!(on_desk.attachments.len(), 1, "o anexo não se perde");
}

#[tokio::test]
async fn falha_ao_decifrar_nao_parece_item_apagado() {
    use omapasswd_core::vault::cache::Cache;
    let (_s, p, vault) = phone("ilegivel@exemplo.com").await;
    let item = p.client.save_item(new_item(&vault, "Aviso", ItemData::SecureNote)).await.unwrap();
    let account = p.client.account().unwrap().unwrap().account_id;
    let dir = p.dir.path().join("accounts").join(account);
    let db = std::fs::read_dir(&dir)
        .unwrap()
        .map(|e| e.unwrap().path())
        .find(|f| f.extension().is_some_and(|x| x == "db" || x == "sqlite"))
        .expect("o cache da conta");
    let mut cache = Cache::open(&db).unwrap();
    let mut stored = cache.item(&vault, &item.id).unwrap();
    stored.envelope = vec![0; 64];
    cache.put_item(&stored, 1, false).unwrap();
    let e = p.client.get_item(vault, item.id).await.unwrap_err();
    assert!(!matches!(e, FfiError::NotFound { .. }), "{e:?}");
}

/// A lista e o detalhe escolhem o mesmo ícone: título, primeiro site e tipo.
#[tokio::test]
async fn icone_pelo_contexto_acompanha_a_edicao() {
    let (_s, p, vault) = phone("icones@exemplo.com").await;
    let c = &p.client;
    let at = |url: &str| ItemData::Login {
        username: "ana".into(),
        password: "x".into(),
        urls: vec![LoginUrlRecord { url: url.into(), exact_host: false, allow_http: false }],
        totp: None,
        recovery_codes: vec![],
    };
    let icon = async |title: &str| {
        let found = c.list_items(Some(vault.clone()), String::new(), vec![]).await.unwrap();
        found.into_iter().find(|i| i.title == title).unwrap().icon.symbol
    };
    let cases = [
        ("GitHub", "https://netflix.com", IconSymbol::Code),
        ("Conta da Ana", "https://github.com/login", IconSymbol::Code),
        ("Banco Exemplo", "", IconSymbol::Landmark),
        ("Conta", "https://exemplo.com", IconSymbol::KeyRound),
    ];
    for (title, url, expected) in cases {
        c.save_item(new_item(&vault, title, at(url))).await.unwrap();
        assert_eq!(icon(title).await, expected, "{title}");
        assert_eq!(item_icon(ItemKind::Login, title.into(), url.into()).symbol, expected, "{title}");
    }
    // O resumo é montado a cada leitura: mudar o título muda o ícone.
    let mut saved = c.save_item(new_item(&vault, "Outra", at(""))).await.unwrap();
    assert_eq!(icon("Outra").await, IconSymbol::KeyRound);
    saved.title = "Netflix".into();
    c.save_item(saved).await.unwrap();
    assert_eq!(icon("Netflix").await, IconSymbol::Play);
}
