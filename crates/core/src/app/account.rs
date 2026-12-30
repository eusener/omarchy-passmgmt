//! Uma conta destravada neste dispositivo: o cofre local, o sync com o
//! servidor e o contexto de rede das operações que falam com ele.

use std::collections::HashMap;

use crate::crypto::account::{AccountKeyRecord, UnlockedAccount, verify_key_record};
use crate::net::SecureClient;
use crate::vault::cache::Cache;
use crate::vault::item::{Item, ItemData, Login};
use crate::vault::store::VaultStore;
use crate::vault::totp::Totp;
use omapasswd_proto::api::AccountResponse;

use super::Error;
use super::device::{DeviceFile, now_ms};

/// Uma conta destravada neste dispositivo.
pub struct OpenAccount {
    pub device: DeviceFile,
    pub unlocked: UnlockedAccount,
    pub store: VaultStore,
    /// Desvio do relógio em relação ao servidor no último sync, em segundos.
    pub clock_skew: Option<i64>,
    /// O registro de chaves veio alterado do servidor (assinado pela conta) e
    /// ainda não foi gravado; `true` quando a chave de conta foi trocada.
    pub record_changed: Option<bool>,
    /// O registro adotado no sync muda o desbloqueio: geração nova da chave de
    /// conta, ou sal ou parâmetros novos da senha (senha trocada em outro
    /// dispositivo). O desbloqueio por biometria deixa de valer.
    pub unlock_changed: bool,
    /// Forças de senha já estimadas pela Watchtower, por HMAC (chave local da
    /// conta) do item e da senha. Some quando a conta trava.
    pub strength_memo: std::sync::Mutex<HashMap<[u8; 32], crate::vault::generator::Strength>>,
    /// API do último sync bem-sucedido, para ouvir os avisos de mudança do
    /// servidor (sync em segundo plano) sem conectar de novo.
    pub events_api: Option<crate::sync::Api>,
}

impl OpenAccount {
    /// Abre a conta e restaura, sem rede, as chaves dos cofres já sincronizados.
    pub fn open(device: DeviceFile, unlocked: UnlockedAccount, cache: Cache) -> Self {
        let mut store = VaultStore::new(cache);
        if let Err(e) =
            crate::sync::restore_keys(&mut store, &unlocked.account_id, &unlocked.public.sign, &unlocked.private.kem)
        {
            tracing::error!(%e, "falha ao restaurar as chaves dos cofres");
        }
        Self {
            device,
            unlocked,
            store,
            clock_skew: None,
            record_changed: None,
            unlock_changed: false,
            strength_memo: Default::default(),
            events_api: None,
        }
    }

    /// Conecta ao servidor conferindo a identidade fixada e monta o `Syncer`.
    pub async fn connect(&mut self) -> Result<(crate::sync::Syncer, crate::net::SecureClient, String), SyncFailure> {
        let link = self.connector()?.open().await?;
        self.attach(link)
    }

    /// O que abrir a conexão pede da conta. A conexão (DNS, TLS e o atestado
    /// da identidade) pode demorar com a rede ruim: quem guarda a conta atrás
    /// de uma trava conecta sem segurá-la e só depois chama [`Self::sync_over`].
    pub fn connector(&self) -> Result<Connector, SyncFailure> {
        Ok(Connector {
            url: self.device.server_url.clone(),
            key: self.device.server_key().map_err(SyncFailure::other)?,
        })
    }

    fn attach(&self, link: Link) -> Result<(crate::sync::Syncer, crate::net::SecureClient, String), SyncFailure> {
        let Link { client, verified } = link;
        let token = self.device.session_token(&self.unlocked).map_err(SyncFailure::other)?;
        let api = crate::sync::Api::new(client.http().clone(), &self.device.server_url, &token);
        let mut syncer = crate::sync::Syncer::new(
            api,
            &self.unlocked.account_id,
            self.unlocked.private.sign.clone(),
            self.unlocked.private.kem.clone(),
        );
        syncer.pin_server_key(verified);
        Ok((syncer, client, token))
    }

    /// Sincroniza com o servidor, conferindo a identidade fixada.
    pub async fn sync(&mut self) -> Result<crate::sync::SyncReport, SyncFailure> {
        let link = self.connector()?.open().await?;
        self.sync_over(link).await
    }

    /// Sincroniza por uma conexão já aberta com [`Connector::open`].
    pub async fn sync_over(&mut self, link: Link) -> Result<crate::sync::SyncReport, SyncFailure> {
        let (mut syncer, client, token) = self.attach(link)?;
        let report = syncer.sync(&mut self.store, now_ms()).await.map_err(|e| match e {
            crate::sync::SyncError::ClientOutdated { ref required } => {
                SyncFailure { message: e.to_string(), offline: false, outdated: Some(required.clone()), revoked: false }
            }
            crate::sync::SyncError::Server { status: 401, .. } => {
                SyncFailure { message: e.to_string(), offline: false, outdated: None, revoked: true }
            }
            other => SyncFailure::other(other),
        })?;
        // Revogações de dispositivos e quantos dispositivos a conta tem (para a
        // comparação na rede local e o aviso de dispositivo único).
        if let Ok(r) = client.http().get(client.url("/v1/devices/revocations")).bearer_auth(&token).send().await
            && let Ok(list) = r.json::<omapasswd_proto::api::RevocationList>().await
        {
            let _ =
                self.store.cache().set_meta("revocations", &serde_json::to_vec(&list.revocations).expect("serializa"));
        }
        if let Ok(r) = client.http().get(client.url("/v1/devices")).bearer_auth(&token).send().await
            && let Ok(list) = r.json::<Vec<omapasswd_proto::api::DeviceSummary>>().await
        {
            let _ = self.store.cache().set_meta("device_count", &(list.len() as u64).to_be_bytes());
        }
        // Métodos de desbloqueio acrescentados ou removidos em outro dispositivo.
        if let Ok(r) = client.http().get(client.url("/v1/account")).bearer_auth(&token).send().await
            && let Ok(me) = r.json::<omapasswd_proto::api::AccountResponse>().await
        {
            // O servidor mostra aos outros as chaves públicas desta conta. Se
            // elas não forem as nossas (nem assinadas por nós), quem
            // compartilhar com esta conta estaria cifrando para outra pessoa.
            let theirs = serde_json::from_slice::<crate::crypto::account::AccountKeyRecord>(&me.key_record).ok();
            let signed = me.key_record_signature.as_deref().is_some_and(|sig| {
                crate::crypto::account::verify_key_record(&me.key_record, sig, &self.unlocked.public.sign).is_ok()
            });
            let ours = &self.device.key_record;
            if theirs
                .as_ref()
                .is_none_or(|r| r.account_id != ours.account_id || (r.public_keys != ours.public_keys && !signed))
            {
                return Err(SyncFailure::other(
                    "o servidor está apresentando chaves públicas desta conta que não são as suas: quem compartilhar com você pode estar cifrando para outra pessoa. Se você trocou as chaves em outro dispositivo (conta comprometida), entre de novo neste",
                ));
            }
            let before = unlock_fingerprint(&self.device.key_record);
            if let Some(rotated) = adopt_record(self, &me) {
                self.unlock_changed |= unlock_fingerprint(&self.device.key_record) != before;
                self.record_changed = Some(self.record_changed.unwrap_or(false) || rotated);
            }
        }
        super::sharing::remember(&self.store, &report);
        self.clock_skew = report.clock_skew;
        self.events_api = Some(syncer.api().clone());
        Ok(report)
    }

    /// Valor de um campo de item, para copiar.
    pub fn field(&self, vault_id: &str, item_id: &str, field: &str) -> Result<String, Error> {
        let item = self.store.get_item(vault_id, item_id).map_err(|e| Error::NotFound(e.to_string()))?;
        if field == "totp" {
            return current_totp(&item);
        }
        let value = match (field, &item.data) {
            ("password", ItemData::Login(l)) => Some(l.password.clone()),
            ("username", ItemData::Login(l)) => Some(l.username.clone()),
            ("password", ItemData::WifiNetwork(w)) => Some(w.password.clone()),
            ("number", ItemData::Card(c)) => Some(c.number.clone()),
            ("cvv", ItemData::Card(c)) => Some(c.cvv.clone()),
            ("cpf", ItemData::Identity(i)) => {
                let mut i = i.clone();
                i.migrate_document();
                Some(i.cpf.clone()).filter(|c| !c.is_empty())
            }
            ("public_key", ItemData::SshKey(k)) => Some(k.public_key.clone()),
            ("fingerprint", ItemData::SshKey(k)) => Some(k.fingerprint.clone()),
            _ => item
                .fields
                .iter()
                .find(|f| f.label.eq_ignore_ascii_case(field) || f.id == field)
                .map(|f| f.value.clone())
                .or_else(|| plain_field(&item, field)),
        };
        value.ok_or_else(|| Error::NotFound(format!("o item não tem o campo {field}")))
    }
}

/// Os demais campos de texto do item, pelo nome que têm no esquema.
fn plain_field(item: &Item, field: &str) -> Option<String> {
    let value = match (field, &item.data) {
        ("notes", _) => item.notes.clone(),
        ("url", ItemData::Login(l)) => l.urls.first()?.url.clone(),
        // Os outros sites do login: `url.1`, `url.2`…
        (f, ItemData::Login(l)) if f.starts_with("url.") => l.urls.get(f[4..].parse::<usize>().ok()?)?.url.clone(),
        (_, ItemData::Card(c)) => match field {
            "pin" => c.pin.clone(),
            "holder" => c.holder.clone(),
            "expiry" => c.expiry.clone(),
            "issuer" => c.issuer.clone(),
            _ => return None,
        },
        ("ssid", ItemData::WifiNetwork(w)) => w.ssid.clone(),
        ("rp_id", ItemData::Passkey(p)) => p.rp_id.clone(),
        ("user_name", ItemData::Passkey(p)) => p.user_name.clone(),
        (_, ItemData::Identity(i)) => serde_json::to_value(i).ok()?.get(field)?.as_str()?.to_owned(),
        _ => return None,
    };
    Some(value).filter(|v| !v.is_empty())
}

/// Endereço e chave fixada do servidor: o bastante para conectar sem a conta.
pub struct Connector {
    url: String,
    key: crate::crypto::sign::SigningPublicKey,
}

/// Uma conexão aberta e conferida com a identidade fixada do servidor.
pub struct Link {
    client: SecureClient,
    verified: crate::crypto::sign::SigningPublicKey,
}

impl Connector {
    pub async fn open(self) -> Result<Link, SyncFailure> {
        let (client, verified) = SecureClient::connect(&self.url, &self.key, now_ms()).await.map_err(|e| match e {
            // Rede, DNS ou servidor fora do ar: o cofre segue offline.
            // Servidor mal configurado: também offline, sem alerta de identidade.
            crate::net::NetError::Http(_)
            | crate::net::NetError::NotReady
            | crate::net::NetError::ServerMisconfigured => {
                SyncFailure { message: e.to_string(), offline: true, outdated: None, revoked: false }
            }
            other => SyncFailure::other(other),
        })?;
        Ok(Link { client, verified: verified.current })
    }
}

/// O que, no registro de chaves, decide se um desbloqueio guardado ainda vale.
fn unlock_fingerprint(r: &AccountKeyRecord) -> (u32, crate::crypto::kdf::KdfSalt, crate::crypto::kdf::KdfParams) {
    (r.account_key_generation, r.kdf_salt, r.kdf_params)
}

/// Por que um sync falhou, para a GUI mostrar o estado certo.
#[derive(Debug, Clone)]
pub struct SyncFailure {
    pub message: String,
    /// Servidor inacessível: as alterações ficam na fila.
    pub offline: bool,
    /// O servidor exige esta versão do cliente.
    pub outdated: Option<String>,
    /// O servidor recusou a sessão deste dispositivo (revogado): nada foi
    /// enviado, e o dispositivo não deve tentar de novo.
    pub revoked: bool,
}

impl SyncFailure {
    pub fn other(e: impl std::fmt::Display) -> Self {
        Self { message: e.to_string(), offline: false, outdated: None, revoked: false }
    }
}

/// O que as operações de dispositivo precisam de uma conta destravada, tirado
/// dela antes de qualquer espera de rede (o cache SQLite não atravessa `await`).
pub struct AccountCtx {
    pub device: DeviceFile,
    pub sign: crate::crypto::sign::SigningSecretKey,
    token: String,
}

impl OpenAccount {
    pub fn ctx(&self) -> Result<AccountCtx, Error> {
        Ok(AccountCtx {
            device: self.device.clone(),
            sign: self.unlocked.private.sign.clone(),
            token: self.device.session_token(&self.unlocked).map_err(Error::internal)?,
        })
    }
}

impl AccountCtx {
    /// Cliente preso à identidade fixada, com o token da sessão.
    pub async fn client(&self) -> Result<(SecureClient, String), Error> {
        let key = self.device.server_key().map_err(Error::internal)?;
        let (client, _) = SecureClient::connect(&self.device.server_url, &key, now_ms())
            .await
            .map_err(|e| Error::Unavailable(format!("servidor inacessível: {e}")))?;
        Ok((client, self.token.clone()))
    }
}

/// Adota o registro do servidor quando ele vem assinado pela conta e não
/// volta a uma geração anterior. Devolve `Some(trocou_a_chave_de_conta)`.
pub fn adopt_record(acc: &mut OpenAccount, me: &AccountResponse) -> Option<bool> {
    let sig = me.key_record_signature.as_deref()?;
    verify_key_record(&me.key_record, sig, &acc.unlocked.public.sign).ok()?;
    let record: AccountKeyRecord = serde_json::from_slice(&me.key_record).ok()?;
    let current = &acc.device.key_record;
    if record.account_id != current.account_id
        || record.public_keys != current.public_keys
        || record.account_key_generation < current.account_key_generation
        || record == *current
    {
        return None;
    }
    let rotated = record.account_key_generation > current.account_key_generation;
    acc.device.key_record = record;
    Some(rotated)
}

/// Código 2FA atual de um login.
pub fn current_totp(item: &Item) -> Result<String, Error> {
    let ItemData::Login(Login { totp: Some(t), .. }) = &item.data else {
        return Err(Error::NotFound("o item não tem código 2FA".into()));
    };
    let totp = Totp::parse(t).map_err(Error::internal)?;
    Ok(totp.code_at((now_ms() / 1000) as u64))
}
