//! Cofres, itens, busca, código 2FA, lixeira, anexos, chaves SSH e gerador.
//!
//! Os tipos de item são espelhados como records e enums do UniFFI. Ao salvar
//! um item que já existe, o que a borda não conhece (campos extras de cartão e
//! identidade, opções do agente SSH, os dados de uma passkey, anexos) vem do
//! item guardado, para que editar no celular nunca apague nada.

use std::fs::File;
use std::io::{Read, Write};
use std::os::fd::FromRawFd;

use omapasswd_core::app::items::{list_detail, migrate, vault_name};
use omapasswd_core::app::{OpenAccount, now_ms, sharing};
use omapasswd_core::vault::generator;
use omapasswd_core::vault::icons;
use omapasswd_core::vault::item as core;
use omapasswd_core::vault::search::{self, Filters};
use omapasswd_core::vault::ssh::KeyType;
use omapasswd_core::vault::store::StoreError;
use omapasswd_core::vault::totp::{Totp, skew_matters};

use crate::client::Client;
use crate::error::FfiError;

#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum ItemKind {
    Login,
    SecureNote,
    Card,
    Identity,
    Document,
    SshKey,
    WifiNetwork,
    Passkey,
}

impl From<core::ItemKind> for ItemKind {
    fn from(k: core::ItemKind) -> Self {
        match k {
            core::ItemKind::Login => Self::Login,
            core::ItemKind::SecureNote => Self::SecureNote,
            core::ItemKind::Card => Self::Card,
            core::ItemKind::Identity => Self::Identity,
            core::ItemKind::Document => Self::Document,
            core::ItemKind::SshKey => Self::SshKey,
            core::ItemKind::WifiNetwork => Self::WifiNetwork,
            core::ItemKind::Passkey => Self::Passkey,
        }
    }
}

impl From<ItemKind> for core::ItemKind {
    fn from(k: ItemKind) -> Self {
        match k {
            ItemKind::Login => Self::Login,
            ItemKind::SecureNote => Self::SecureNote,
            ItemKind::Card => Self::Card,
            ItemKind::Identity => Self::Identity,
            ItemKind::Document => Self::Document,
            ItemKind::SshKey => Self::SshKey,
            ItemKind::WifiNetwork => Self::WifiNetwork,
            ItemKind::Passkey => Self::Passkey,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum WifiSecurity {
    Open,
    WpaPsk,
    Sae,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum FieldKind {
    Text,
    Hidden,
    Url,
    Email,
    Phone,
    Date,
    Totp,
}

#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct LoginUrlRecord {
    pub url: String,
    pub exact_host: bool,
    pub allow_http: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct RecoveryCodeRecord {
    pub code: String,
    pub used: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct CustomFieldRecord {
    /// Vazio num campo novo: o `core` atribui.
    pub id: String,
    pub label: String,
    pub kind: FieldKind,
    pub value: String,
}

#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct AttachmentInfo {
    pub id: String,
    pub file_name: String,
    pub mime_type: String,
    pub size: u64,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, uniffi::Record)]
pub struct CardData {
    pub holder: String,
    pub number: String,
    pub expiry: String,
    pub cvv: String,
    pub pin: String,
    pub brand: String,
    pub kind: String,
    pub issuer: String,
    pub valid_from: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, uniffi::Record)]
pub struct IdentityData {
    pub full_name: String,
    pub email: String,
    pub phone: String,
    pub birth_date: String,
    pub address_line1: String,
    pub address_line2: String,
    pub address_number: String,
    pub neighborhood: String,
    pub city: String,
    pub state: String,
    pub postal_code: String,
    pub country: String,
    pub cpf: String,
    pub rg: String,
    pub rg_issuer: String,
    pub rg_state: String,
    pub cnh_number: String,
    pub cnh_category: String,
    pub cnh_expiry: String,
    pub passport_number: String,
    pub passport_expiry: String,
    pub other_document: String,
}

/// Os dados de cada tipo de item. Documento e passkey só são mostrados: o
/// celular não os cria.
// A identidade é a maior variante; os itens atravessam a borda um de cada vez
// e viram objetos Kotlin, então o `Box` não economizaria nada.
#[allow(clippy::large_enum_variant)]
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Enum)]
pub enum ItemData {
    Login {
        username: String,
        password: String,
        urls: Vec<LoginUrlRecord>,
        totp: Option<String>,
        recovery_codes: Vec<RecoveryCodeRecord>,
    },
    SecureNote,
    Card {
        card: CardData,
    },
    Identity {
        identity: IdentityData,
    },
    Document,
    SshKey {
        private_key: String,
        public_key: String,
        fingerprint: String,
    },
    WifiNetwork {
        ssid: String,
        security: WifiSecurity,
        password: String,
        hidden: bool,
    },
    Passkey {
        rp_id: String,
        user_name: String,
    },
}

/// Um item completo.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct ItemRecord {
    pub vault_id: String,
    /// Vazio num item novo.
    pub id: String,
    pub title: String,
    pub notes: String,
    pub favorite: bool,
    pub tags: Vec<String>,
    pub fields: Vec<CustomFieldRecord>,
    /// Só leitura: anexos mudam por [`Client::add_attachment`] e
    /// [`Client::remove_attachment`].
    pub attachments: Vec<AttachmentInfo>,
    pub created_at: i64,
    pub updated_at: i64,
    /// Um conflito foi resolvido sozinho (a versão perdedora está no histórico).
    pub conflict_resolved: bool,
    /// Alterado aqui e ainda não enviado ao servidor.
    pub pending: bool,
    pub data: ItemData,
}

/// O desenho do ícone de um item (nomes do Lucide).
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum IconSymbol {
    Bitcoin,
    Landmark,
    Scale,
    Code,
    Server,
    Database,
    Router,
    Sparkles,
    Briefcase,
    Mail,
    MessageCircle,
    Play,
    Music,
    Gamepad2,
    Camera,
    Palette,
    Cloud,
    Utensils,
    ShoppingBag,
    Package,
    Plane,
    Car,
    HeartPulse,
    Dumbbell,
    PawPrint,
    GraduationCap,
    Newspaper,
    Ticket,
    Zap,
    Smartphone,
    BellRing,
    KeyRound,
    CreditCard,
    FileText,
    IdCard,
    Wifi,
    Terminal,
}

impl From<icons::Symbol> for IconSymbol {
    fn from(s: icons::Symbol) -> Self {
        match s {
            icons::Symbol::Bitcoin => Self::Bitcoin,
            icons::Symbol::Landmark => Self::Landmark,
            icons::Symbol::Scale => Self::Scale,
            icons::Symbol::Code => Self::Code,
            icons::Symbol::Server => Self::Server,
            icons::Symbol::Database => Self::Database,
            icons::Symbol::Router => Self::Router,
            icons::Symbol::Sparkles => Self::Sparkles,
            icons::Symbol::Briefcase => Self::Briefcase,
            icons::Symbol::Mail => Self::Mail,
            icons::Symbol::MessageCircle => Self::MessageCircle,
            icons::Symbol::Play => Self::Play,
            icons::Symbol::Music => Self::Music,
            icons::Symbol::Gamepad2 => Self::Gamepad2,
            icons::Symbol::Camera => Self::Camera,
            icons::Symbol::Palette => Self::Palette,
            icons::Symbol::Cloud => Self::Cloud,
            icons::Symbol::Utensils => Self::Utensils,
            icons::Symbol::ShoppingBag => Self::ShoppingBag,
            icons::Symbol::Package => Self::Package,
            icons::Symbol::Plane => Self::Plane,
            icons::Symbol::Car => Self::Car,
            icons::Symbol::HeartPulse => Self::HeartPulse,
            icons::Symbol::Dumbbell => Self::Dumbbell,
            icons::Symbol::PawPrint => Self::PawPrint,
            icons::Symbol::GraduationCap => Self::GraduationCap,
            icons::Symbol::Newspaper => Self::Newspaper,
            icons::Symbol::Ticket => Self::Ticket,
            icons::Symbol::Zap => Self::Zap,
            icons::Symbol::Smartphone => Self::Smartphone,
            icons::Symbol::BellRing => Self::BellRing,
            icons::Symbol::KeyRound => Self::KeyRound,
            icons::Symbol::CreditCard => Self::CreditCard,
            icons::Symbol::FileText => Self::FileText,
            icons::Symbol::IdCard => Self::IdCard,
            icons::Symbol::Wifi => Self::Wifi,
            icons::Symbol::Terminal => Self::Terminal,
        }
    }
}

/// O matiz do ícone; as cores são da interface.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum IconHue {
    Blue,
    Green,
    Purple,
    Yellow,
    Cyan,
    Red,
    Neutral,
}

impl From<icons::Hue> for IconHue {
    fn from(h: icons::Hue) -> Self {
        match h {
            icons::Hue::Blue => Self::Blue,
            icons::Hue::Green => Self::Green,
            icons::Hue::Purple => Self::Purple,
            icons::Hue::Yellow => Self::Yellow,
            icons::Hue::Cyan => Self::Cyan,
            icons::Hue::Red => Self::Red,
            icons::Hue::Neutral => Self::Neutral,
        }
    }
}

/// O ícone de um item, escolhido pelo contexto dele, sem rede.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Record)]
pub struct ItemIcon {
    pub symbol: IconSymbol,
    pub hue: IconHue,
}

impl From<icons::ItemIcon> for ItemIcon {
    fn from(i: icons::ItemIcon) -> Self {
        Self { symbol: i.symbol.into(), hue: i.hue.into() }
    }
}

/// Uma linha da lista, sem segredos.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct ItemSummary {
    pub vault_id: String,
    pub id: String,
    pub kind: ItemKind,
    pub title: String,
    /// O subtítulo (usuário, últimos dígitos do cartão…).
    pub detail: String,
    pub favorite: bool,
    pub has_totp: bool,
    /// O campo da cópia rápida (`password`, `number`, `public_key`…), para
    /// [`Client::field`].
    pub main_field: Option<String>,
    pub pending: bool,
    pub updated_at: i64,
    pub icon: ItemIcon,
}

/// Uma versão anterior do item.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct ItemRevision {
    pub rev: u64,
    pub created_at: i64,
    /// A versão perdeu num conflito resolvido no sync.
    pub conflict: bool,
    pub item: ItemRecord,
}

#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct TrashedItem {
    pub item: ItemSummary,
    pub deleted_at: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct VaultInfo {
    pub vault_id: String,
    pub name: String,
    /// Tem outros membros além desta conta.
    pub shared: bool,
    /// `owner`, `write` ou `read`; `None` no cofre pessoal antigo sem registro.
    pub permission: Option<String>,
    pub read_only: bool,
    pub item_count: u64,
}

/// O código 2FA de agora.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct TotpCode {
    pub code: String,
    pub period_secs: u64,
    pub remaining_secs: u64,
    /// O relógio do aparelho difere do servidor em mais de 30 s: o código
    /// pode estar errado.
    pub clock_warning: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct TotpInfo {
    pub issuer: Option<String>,
    pub account: Option<String>,
    pub digits: u32,
    pub period_secs: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Record)]
pub struct PasswordOptions {
    pub length: u32,
    pub lowercase: bool,
    pub uppercase: bool,
    pub digits: bool,
    pub symbols: bool,
    pub avoid_ambiguous: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct PassphraseOptions {
    pub words: u32,
    pub separator: String,
    pub capitalize: bool,
    pub include_digit: bool,
}

// ---------------------------------------------------------------------------
// Conversões
// ---------------------------------------------------------------------------

fn field_kind(k: core::FieldKind) -> FieldKind {
    match k {
        core::FieldKind::Text => FieldKind::Text,
        core::FieldKind::Hidden => FieldKind::Hidden,
        core::FieldKind::Url => FieldKind::Url,
        core::FieldKind::Email => FieldKind::Email,
        core::FieldKind::Phone => FieldKind::Phone,
        core::FieldKind::Date => FieldKind::Date,
        core::FieldKind::Totp => FieldKind::Totp,
    }
}

fn core_field_kind(k: FieldKind) -> core::FieldKind {
    match k {
        FieldKind::Text => core::FieldKind::Text,
        FieldKind::Hidden => core::FieldKind::Hidden,
        FieldKind::Url => core::FieldKind::Url,
        FieldKind::Email => core::FieldKind::Email,
        FieldKind::Phone => core::FieldKind::Phone,
        FieldKind::Date => core::FieldKind::Date,
        FieldKind::Totp => core::FieldKind::Totp,
    }
}

fn wifi(s: core::WifiSecurity) -> WifiSecurity {
    match s {
        core::WifiSecurity::Open => WifiSecurity::Open,
        core::WifiSecurity::WpaPsk => WifiSecurity::WpaPsk,
        core::WifiSecurity::Sae => WifiSecurity::Sae,
    }
}

fn core_wifi(s: WifiSecurity) -> core::WifiSecurity {
    match s {
        WifiSecurity::Open => core::WifiSecurity::Open,
        WifiSecurity::WpaPsk => core::WifiSecurity::WpaPsk,
        WifiSecurity::Sae => core::WifiSecurity::Sae,
    }
}

fn attachment(a: &core::AttachmentRef) -> AttachmentInfo {
    AttachmentInfo { id: a.id.clone(), file_name: a.file_name.clone(), mime_type: a.mime_type.clone(), size: a.size }
}

fn data(d: &core::ItemData) -> ItemData {
    match d {
        core::ItemData::Login(l) => ItemData::Login {
            username: l.username.clone(),
            password: l.password.clone(),
            urls: l
                .urls
                .iter()
                .map(|u| LoginUrlRecord { url: u.url.clone(), exact_host: u.exact_host, allow_http: u.allow_http })
                .collect(),
            totp: l.totp.clone(),
            recovery_codes: l
                .recovery_codes
                .iter()
                .map(|c| RecoveryCodeRecord { code: c.code.clone(), used: c.used })
                .collect(),
        },
        core::ItemData::SecureNote => ItemData::SecureNote,
        core::ItemData::Card(c) => ItemData::Card {
            card: CardData {
                holder: c.holder.clone(),
                number: c.number.clone(),
                expiry: c.expiry.clone(),
                cvv: c.cvv.clone(),
                pin: c.pin.clone(),
                brand: c.brand.clone(),
                kind: c.kind.clone(),
                issuer: c.issuer.clone(),
                valid_from: c.valid_from.clone(),
            },
        },
        core::ItemData::Identity(i) => ItemData::Identity {
            identity: IdentityData {
                full_name: i.full_name.clone(),
                email: i.email.clone(),
                phone: i.phone.clone(),
                birth_date: i.birth_date.clone(),
                address_line1: i.address_line1.clone(),
                address_line2: i.address_line2.clone(),
                address_number: i.address_number.clone(),
                neighborhood: i.neighborhood.clone(),
                city: i.city.clone(),
                state: i.state.clone(),
                postal_code: i.postal_code.clone(),
                country: i.country.clone(),
                cpf: i.cpf.clone(),
                rg: i.rg.clone(),
                rg_issuer: i.rg_issuer.clone(),
                rg_state: i.rg_state.clone(),
                cnh_number: i.cnh_number.clone(),
                cnh_category: i.cnh_category.clone(),
                cnh_expiry: i.cnh_expiry.clone(),
                passport_number: i.passport_number.clone(),
                passport_expiry: i.passport_expiry.clone(),
                other_document: i.other_document.clone(),
            },
        },
        core::ItemData::Document => ItemData::Document,
        core::ItemData::SshKey(k) => ItemData::SshKey {
            private_key: k.private_key.clone(),
            public_key: k.public_key.clone(),
            fingerprint: k.fingerprint.clone(),
        },
        core::ItemData::WifiNetwork(w) => ItemData::WifiNetwork {
            ssid: w.ssid.clone(),
            security: wifi(w.security),
            password: w.password.clone(),
            hidden: w.hidden,
        },
        core::ItemData::Passkey(p) => ItemData::Passkey { rp_id: p.rp_id.clone(), user_name: p.user_name.clone() },
    }
}

/// Os dados da borda sobre os guardados (`stored`), sem perder o que a borda
/// não carrega.
fn core_data(d: ItemData, stored: Option<&core::ItemData>) -> Result<core::ItemData, FfiError> {
    Ok(match d {
        ItemData::Login { username, password, urls, totp, recovery_codes } => core::ItemData::Login(core::Login {
            username,
            password,
            urls: urls
                .into_iter()
                .map(|u| core::LoginUrl { url: u.url, exact_host: u.exact_host, allow_http: u.allow_http })
                .collect(),
            totp: totp.filter(|t| !t.trim().is_empty()),
            recovery_codes: recovery_codes
                .into_iter()
                .map(|c| core::RecoveryCode { code: c.code, used: c.used })
                .collect(),
        }),
        ItemData::SecureNote => core::ItemData::SecureNote,
        ItemData::Card { card: c } => {
            let extra = match stored {
                Some(core::ItemData::Card(s)) => s.extra.clone(),
                _ => Default::default(),
            };
            core::ItemData::Card(core::Card {
                holder: c.holder,
                number: c.number,
                expiry: c.expiry,
                cvv: c.cvv,
                pin: c.pin,
                brand: c.brand,
                kind: c.kind,
                issuer: c.issuer,
                valid_from: c.valid_from,
                extra,
            })
        }
        ItemData::Identity { identity: i } => {
            let extra = match stored {
                Some(core::ItemData::Identity(s)) => s.extra.clone(),
                _ => Default::default(),
            };
            core::ItemData::Identity(core::Identity {
                full_name: i.full_name,
                email: i.email,
                phone: i.phone,
                birth_date: i.birth_date,
                address_line1: i.address_line1,
                address_line2: i.address_line2,
                address_number: i.address_number,
                neighborhood: i.neighborhood,
                city: i.city,
                state: i.state,
                postal_code: i.postal_code,
                country: i.country,
                document_number: String::new(),
                cpf: i.cpf,
                rg: i.rg,
                rg_issuer: i.rg_issuer,
                rg_state: i.rg_state,
                cnh_number: i.cnh_number,
                cnh_category: i.cnh_category,
                cnh_expiry: i.cnh_expiry,
                passport_number: i.passport_number,
                passport_expiry: i.passport_expiry,
                other_document: i.other_document,
                extra,
            })
        }
        ItemData::SshKey { private_key, public_key, fingerprint } => {
            let (use_in_agent, allow_forwarding) = match stored {
                Some(core::ItemData::SshKey(s)) => (s.use_in_agent, s.allow_forwarding),
                _ => (false, false),
            };
            core::ItemData::SshKey(core::SshKey {
                private_key,
                public_key,
                fingerprint,
                use_in_agent,
                allow_forwarding,
            })
        }
        ItemData::WifiNetwork { ssid, security, password, hidden } => {
            core::ItemData::WifiNetwork(core::WifiNetwork { ssid, security: core_wifi(security), password, hidden })
        }
        ItemData::Document | ItemData::Passkey { .. } => match stored {
            Some(s @ (core::ItemData::Document | core::ItemData::Passkey(_))) => s.clone(),
            _ => return Err(FfiError::Invalid { detail: "o celular não cria documentos nem passkeys".into() }),
        },
    })
}

fn record(acc: &OpenAccount, vault_id: &str, item: &core::Item) -> ItemRecord {
    let mut item = item.clone();
    migrate(&mut item);
    ItemRecord {
        vault_id: vault_id.to_owned(),
        id: item.id.clone(),
        title: item.title.clone(),
        notes: item.notes.clone(),
        favorite: item.favorite,
        tags: item.tags.clone(),
        fields: item
            .fields
            .iter()
            .map(|f| CustomFieldRecord {
                id: f.id.clone(),
                label: f.label.clone(),
                kind: field_kind(f.kind),
                value: f.value.clone(),
            })
            .collect(),
        attachments: item.attachments.iter().map(attachment).collect(),
        created_at: item.created_at,
        updated_at: item.updated_at,
        conflict_resolved: item.conflict_resolved,
        pending: acc.store.is_pending(vault_id, &item.id).unwrap_or(false),
        data: data(&item.data),
    }
}

fn main_field(item: &core::Item) -> Option<String> {
    match &item.data {
        core::ItemData::Login(l) if !l.password.is_empty() => Some("password"),
        core::ItemData::WifiNetwork(w) if !w.password.is_empty() => Some("password"),
        core::ItemData::Card(c) if !c.number.is_empty() => Some("number"),
        core::ItemData::SshKey(_) => Some("public_key"),
        _ => None,
    }
    .map(str::to_owned)
}

pub(crate) fn summary(acc: &OpenAccount, vault_id: &str, item: &core::Item) -> ItemSummary {
    ItemSummary {
        vault_id: vault_id.to_owned(),
        id: item.id.clone(),
        kind: item.kind().into(),
        title: item.title.clone(),
        detail: list_detail(item),
        favorite: item.favorite,
        has_totp: matches!(&item.data, core::ItemData::Login(l) if l.totp.is_some()),
        main_field: main_field(item),
        pending: acc.store.is_pending(vault_id, &item.id).unwrap_or(false),
        updated_at: item.updated_at,
        icon: icons::for_item(item.kind(), &item.title, site(item)).into(),
    }
}

/// O primeiro site de um login, como foi salvo.
fn site(item: &core::Item) -> &str {
    match &item.data {
        core::ItemData::Login(l) => l.urls.first().map_or("", |u| u.url.as_str()),
        _ => "",
    }
}

fn get(acc: &OpenAccount, vault_id: &str, item_id: &str) -> Result<core::Item, FfiError> {
    acc.store.get_item(vault_id, item_id).map_err(store_error)
}

/// Só um item que não existe, ou está na lixeira, é `NotFound`: a tela fecha
/// o detalhe quando o recebe. Uma falha ao decifrar é outra coisa.
fn store_error(e: StoreError) -> FfiError {
    match e {
        StoreError::NotFound(_) => FfiError::NotFound { detail: "item não encontrado".into() },
        e => FfiError::internal(e),
    }
}

/// O item como base de uma edição. Apagado em outro dispositivo enquanto o
/// usuário editava, ele ainda está na lixeira, e salvar o traz de volta.
fn get_for_edit(acc: &OpenAccount, vault_id: &str, item_id: &str) -> Result<core::Item, FfiError> {
    match acc.store.get_item(vault_id, item_id) {
        Err(StoreError::NotFound(_)) => acc
            .store
            .trash(vault_id)
            .map_err(store_error)?
            .into_iter()
            .find(|t| t.item.id == item_id)
            .map(|t| t.item)
            .ok_or_else(|| store_error(StoreError::NotFound(item_id.to_owned()))),
        other => other.map_err(store_error),
    }
}

/// Assume o descritor que o app destacou (`ParcelFileDescriptor.detachFd`):
/// o arquivo é fechado aqui.
fn take_fd(fd: i32) -> Result<File, FfiError> {
    if fd < 0 {
        return Err(FfiError::Invalid { detail: "descritor de arquivo inválido".into() });
    }
    // SAFETY: o app passa a posse de um descritor aberto e não o usa mais.
    Ok(unsafe { File::from_raw_fd(fd) })
}

impl Client {
    async fn with_acc<T>(&self, f: impl FnOnce(&mut OpenAccount) -> Result<T, FfiError>) -> Result<T, FfiError> {
        let mut st = self.state.lock().await;
        let acc = st.open.as_mut().ok_or(FfiError::Locked)?;
        f(acc)
    }

    fn changed(&self) {
        self.listener.on_items_changed();
        self.kick_sync();
    }
}

#[uniffi::export(async_runtime = "tokio")]
impl Client {
    pub async fn vaults(&self) -> Result<Vec<VaultInfo>, FfiError> {
        self.with_acc(|acc| {
            Ok(acc
                .store
                .vault_ids()
                .into_iter()
                .map(|id| {
                    let (permission, shared) = sharing::vault_info(acc, &id);
                    VaultInfo {
                        name: vault_name(acc, &id),
                        shared,
                        permission: permission.map(str::to_owned),
                        read_only: acc.require_write(&id).is_err(),
                        item_count: acc.store.item_count(&id).unwrap_or(0) as u64,
                        vault_id: id,
                    }
                })
                .collect())
        })
        .await
    }

    /// Os itens de um cofre (de todos, com `None`), filtrados por tipo e pela
    /// busca. Sem busca, na ordem do `core` (favoritos e mais usados primeiro).
    pub async fn list_items(
        &self,
        vault_id: Option<String>,
        query: String,
        kinds: Vec<ItemKind>,
    ) -> Result<Vec<ItemSummary>, FfiError> {
        self.with_acc(|acc| {
            let mut all = Vec::new();
            for v in acc.store.vault_ids() {
                if vault_id.as_ref().is_some_and(|w| *w != v) {
                    continue;
                }
                for item in acc.store.list_items(&v).map_err(FfiError::internal)? {
                    all.push((v.clone(), item));
                }
            }
            let filters = Filters { kinds: kinds.into_iter().map(Into::into).collect(), ..Default::default() };
            let hits = search::search(all.iter().map(|(v, i)| (v.as_str(), i)), &query, &filters);
            Ok(hits
                .iter()
                .filter_map(|h| all.iter().find(|(v, i)| *v == h.vault_id && i.id == h.item_id))
                .map(|(v, i)| summary(acc, v, i))
                .collect())
        })
        .await
    }

    pub async fn get_item(&self, vault_id: String, item_id: String) -> Result<ItemRecord, FfiError> {
        self.with_acc(|acc| Ok(record(acc, &vault_id, &get(acc, &vault_id, &item_id)?))).await
    }

    /// Valor de um campo para copiar (`password`, `username`, `number`,
    /// `cvv`, `cpf`, `public_key`, `fingerprint`, `totp` ou um campo extra).
    pub async fn field(&self, vault_id: String, item_id: String, field: String) -> Result<String, FfiError> {
        self.with_acc(|acc| Ok(acc.field(&vault_id, &item_id, &field)?)).await
    }

    pub async fn totp(&self, vault_id: String, item_id: String) -> Result<TotpCode, FfiError> {
        self.with_acc(|acc| {
            let item = get(acc, &vault_id, &item_id)?;
            let core::ItemData::Login(core::Login { totp: Some(t), .. }) = &item.data else {
                return Err(FfiError::NotFound { detail: "o item não tem código 2FA".into() });
            };
            let totp = Totp::parse(t).map_err(|e| FfiError::Invalid { detail: e.to_string() })?;
            let now = (now_ms() / 1000) as u64;
            Ok(TotpCode {
                code: totp.code_at(now),
                period_secs: totp.period,
                remaining_secs: totp.remaining(now),
                clock_warning: acc.clock_skew.is_some_and(skew_matters),
            })
        })
        .await
    }

    /// Cria (id vazio) ou edita um item.
    pub async fn save_item(&self, item: ItemRecord) -> Result<ItemRecord, FfiError> {
        let out = self
            .with_acc(|acc| {
                let vault_id = item.vault_id.clone();
                let stored = if item.id.is_empty() { None } else { Some(get_for_edit(acc, &vault_id, &item.id)?) };
                let data = core_data(item.data, stored.as_ref().map(|s| &s.data))?;
                let mut next = stored.unwrap_or_else(|| core::Item::new(String::new(), String::new(), data.clone(), 0));
                next.title = item.title;
                next.notes = item.notes;
                next.favorite = item.favorite;
                next.tags = item.tags;
                next.fields = item
                    .fields
                    .into_iter()
                    .map(|f| core::CustomField {
                        id: if f.id.is_empty() {
                            omapasswd_core::crypto::account::new_id().unwrap_or_default()
                        } else {
                            f.id
                        },
                        label: f.label,
                        kind: core_field_kind(f.kind),
                        value: f.value,
                    })
                    .collect();
                next.data = data;
                let saved = acc.save_item(&vault_id, next)?;
                Ok(record(acc, &vault_id, &saved))
            })
            .await?;
        self.changed();
        Ok(out)
    }

    /// As versões anteriores do item, a mais nova primeiro.
    pub async fn item_history(&self, vault_id: String, item_id: String) -> Result<Vec<ItemRevision>, FfiError> {
        self.with_acc(|acc| {
            let revs = acc.store.history(&vault_id, &item_id).map_err(FfiError::internal)?;
            Ok(revs
                .into_iter()
                .map(|r| ItemRevision {
                    rev: r.rev,
                    created_at: r.created_at,
                    conflict: r.conflict,
                    item: record(acc, &vault_id, &r.item),
                })
                .collect())
        })
        .await
    }

    /// Volta o item a uma versão anterior (vira uma edição nova).
    pub async fn restore_revision(&self, vault_id: String, item_id: String, rev: u64) -> Result<(), FfiError> {
        self.with_acc(|acc| Ok(acc.restore_revision(&vault_id, &item_id, rev)?)).await?;
        self.changed();
        Ok(())
    }

    /// Manda para a lixeira; [`Client::restore_item`] desfaz.
    pub async fn delete_item(&self, vault_id: String, item_id: String) -> Result<(), FfiError> {
        self.with_acc(|acc| Ok(acc.trash_item(&vault_id, &item_id)?)).await?;
        self.changed();
        Ok(())
    }

    /// Tira da lixeira (o "Desfazer" depois de apagar e a restauração na lixeira).
    pub async fn restore_item(&self, vault_id: String, item_id: String) -> Result<(), FfiError> {
        self.with_acc(|acc| Ok(acc.restore_item(&vault_id, &item_id)?)).await?;
        self.changed();
        Ok(())
    }

    pub async fn trash(&self) -> Result<Vec<TrashedItem>, FfiError> {
        self.with_acc(|acc| {
            let mut out = Vec::new();
            for v in acc.store.vault_ids() {
                for t in acc.store.trash(&v).map_err(FfiError::internal)? {
                    out.push(TrashedItem { item: summary(acc, &v, &t.item), deleted_at: t.deleted_at });
                }
            }
            Ok(out)
        })
        .await
    }

    /// Anexa o arquivo aberto pelo seletor do sistema (até 50 MB). `fd` é um
    /// descritor destacado pelo app, fechado aqui.
    pub async fn add_attachment(
        &self,
        vault_id: String,
        item_id: String,
        file_name: String,
        fd: i32,
    ) -> Result<AttachmentInfo, FfiError> {
        let mut file = take_fd(fd)?;
        let limit = omapasswd_core::vault::store::MAX_ATTACHMENT_BYTES;
        let mut bytes = zeroize::Zeroizing::new(Vec::new());
        (&mut file).take(limit + 1).read_to_end(&mut bytes).map_err(FfiError::internal)?;
        let out =
            self.with_acc(|acc| Ok(attachment(&acc.add_attachment(&vault_id, &item_id, &file_name, &bytes)?))).await?;
        self.changed();
        Ok(out)
    }

    /// Grava o anexo decifrado no arquivo escolhido ("Salvar como" ou o
    /// arquivo temporário para abrir em outro app).
    pub async fn save_attachment(
        &self,
        vault_id: String,
        item_id: String,
        attachment_id: String,
        fd: i32,
    ) -> Result<(), FfiError> {
        let mut file = take_fd(fd)?;
        let bytes = self.with_acc(|acc| Ok(acc.read_attachment(&vault_id, &item_id, &attachment_id)?.1)).await?;
        file.write_all(&bytes).map_err(FfiError::internal)?;
        file.sync_all().map_err(FfiError::internal)
    }

    pub async fn remove_attachment(
        &self,
        vault_id: String,
        item_id: String,
        attachment_id: String,
    ) -> Result<(), FfiError> {
        self.with_acc(|acc| Ok(acc.remove_attachment(&vault_id, &item_id, &attachment_id)?)).await?;
        self.changed();
        Ok(())
    }

    /// Gera uma chave Ed25519 e a guarda como item novo.
    pub async fn create_ssh_key(
        &self,
        vault_id: String,
        title: Option<String>,
        comment: String,
    ) -> Result<ItemRecord, FfiError> {
        let key = omapasswd_core::app::items::generate_ssh_key(KeyType::Ed25519, comment).await?;
        let out = self
            .with_acc(|acc| {
                let item = acc.save_ssh_key(&vault_id, title, key)?;
                Ok(record(acc, &vault_id, &item))
            })
            .await?;
        self.changed();
        Ok(out)
    }

    /// Importa uma chave privada OpenSSH (ou PEM), com a senha se ela tiver.
    pub async fn import_ssh_key(
        &self,
        vault_id: String,
        title: Option<String>,
        text: String,
        passphrase: Option<String>,
    ) -> Result<ItemRecord, FfiError> {
        let key = omapasswd_core::app::items::import_ssh_key(text, passphrase).await?;
        let out = self
            .with_acc(|acc| {
                let item = acc.save_ssh_key(&vault_id, title, key)?;
                Ok(record(acc, &vault_id, &item))
            })
            .await?;
        self.changed();
        Ok(out)
    }
}

/// O ícone de um item aberto, pela mesma regra da lista ([`ItemSummary::icon`]).
#[uniffi::export]
pub fn item_icon(kind: ItemKind, title: String, site: String) -> ItemIcon {
    icons::for_item(kind.into(), &title, &site).into()
}

/// Lê um segredo 2FA (`otpauth://` ou base32) lido de um QR, para criar o login.
#[uniffi::export]
pub fn parse_totp(text: String) -> Result<TotpInfo, FfiError> {
    let t = Totp::parse(&text).map_err(|e| FfiError::Invalid { detail: e.to_string() })?;
    Ok(TotpInfo { issuer: t.issuer.clone(), account: t.account.clone(), digits: t.digits, period_secs: t.period })
}

/// O código atual de um segredo 2FA ainda não salvo (a leitura do QR mostra
/// o código antes de guardar). Sem conta aberta, não há aviso de relógio.
#[uniffi::export]
pub fn totp_code(text: String) -> Result<TotpCode, FfiError> {
    let t = Totp::parse(&text).map_err(|e| FfiError::Invalid { detail: e.to_string() })?;
    let now = (now_ms() / 1000) as u64;
    Ok(TotpCode { code: t.code_at(now), period_secs: t.period, remaining_secs: t.remaining(now), clock_warning: false })
}

#[uniffi::export]
pub fn generate_password(options: PasswordOptions) -> Result<String, FfiError> {
    let value = generator::password(&generator::PasswordOptions {
        length: options.length as usize,
        lowercase: options.lowercase,
        uppercase: options.uppercase,
        digits: options.digits,
        symbols: options.symbols,
        avoid_ambiguous: options.avoid_ambiguous,
    })
    .map_err(|e| FfiError::Invalid { detail: e.to_string() })?;
    Ok(value.as_str().to_owned())
}

#[uniffi::export]
pub fn generate_passphrase(options: PassphraseOptions) -> Result<String, FfiError> {
    let value = generator::passphrase(&generator::PassphraseOptions {
        words: options.words as usize,
        separator: options.separator,
        capitalize: options.capitalize,
        include_digit: options.include_digit,
    })
    .map_err(|e| FfiError::Invalid { detail: e.to_string() })?;
    Ok(value.as_str().to_owned())
}

/// Força estimada (0 a 4), com palavras do item como contexto.
#[uniffi::export]
pub fn password_strength(password: String, context: Vec<String>) -> u8 {
    let context: Vec<&str> = context.iter().map(String::as_str).collect();
    generator::strength(&password, &context) as u8
}
