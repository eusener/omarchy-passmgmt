//! Chaves de segurança FIDO2: cadastro, desbloqueio, remoção e o segundo
//! fator para registrar dispositivos.
//!
//! Uma credencial criada aqui serve aos dois usos. O `hmac-secret` dela vira
//! a KEK que embrulha a chave de conta (método sincronizado no
//! `AccountKeyRecord`, assinado pela conta), e a assinatura WebAuthn dela é o
//! segundo fator no servidor. Remover uma chave troca a chave de conta e
//! reembrulha só para a senha e as chaves que ficam.
//!
//! O toque na chave pode demorar: nada aqui segura a sessão enquanto espera.

use omapasswd_core::crypto::account::{
    AccountKeyRecord, PASSWORD_METHOD, add_fido2_method, rotate_account_key, sign_key_record, unlock_with_account_key,
    unlock_with_method, verify_key_record,
};
use omapasswd_core::crypto::fido::{self, Fido2Method, FidoError};
use omapasswd_core::crypto::kdf::{self, SecretKey};
use omapasswd_core::net::SecureClient;
use omapasswd_core::vault::cache::Cache;
use omapasswd_proto::api::{
    AccountResponse, KeyRecordUpdate, SecondFactorAnswer, SecondFactorChallenge, SecondFactorRequire, SecondFactorStart,
};
use omapasswd_proto::ipc::codes;
use secrecy::SecretString;
use serde::Deserialize;
use serde_json::{Value, json};

use super::accounts::{self, DeviceFile, now_ms};
use super::session::{Daemon, MethodError, MethodResult, OpenAccount, Session, pick_account};

/// Depois de 14 dias sem a senha mestra neste dispositivo, ela volta a ser
/// exigida, para não ser esquecida.
pub const PASSWORD_INTERVAL_MS: i64 = 14 * 24 * 60 * 60 * 1000;

fn err(code: i64, message: impl Into<String>) -> MethodError {
    MethodError::new(code, message)
}

pub fn fido_error(e: FidoError) -> MethodError {
    err(codes::SECURITY_KEY, e.to_string())
}

/// As chaves cadastradas num registro.
pub fn methods(record: &AccountKeyRecord) -> Vec<Fido2Method> {
    record.wrapped_account_keys.iter().filter_map(|w| w.fido2.clone()).collect()
}

/// A senha mestra é exigida no próximo desbloqueio deste dispositivo?
pub fn password_due(password_used_at: i64, now: i64) -> bool {
    now.saturating_sub(password_used_at) >= PASSWORD_INTERVAL_MS
}

async fn blocking<T: Send + 'static>(f: impl FnOnce() -> T + Send + 'static) -> T {
    tokio::task::spawn_blocking(f).await.expect("tarefa da chave de segurança")
}

/// Estado para a tela de desbloqueio: botão da chave, senha exigida e aviso
/// de biblioteca ou leitor ausente.
pub fn status(d: &Daemon, data_dir: &std::path::Path) -> Value {
    let devices = accounts::load_all(data_dir);
    let enrolled: Vec<&DeviceFile> = devices.iter().filter(|x| !methods(&x.key_record).is_empty()).collect();
    if enrolled.is_empty() {
        return json!({ "enrolled": false });
    }
    let now = now_ms();
    let reader = d.authenticator.devices();
    json!({
        "enrolled": true,
        "password_required": enrolled.iter().all(|x| password_due(x.password_used_at, now)),
        "library": reader != Err(FidoError::Unavailable),
        "connected": reader.unwrap_or(0) > 0,
    })
}

/// `unlock.fido2 {pin}`: destrava as contas travadas que têm chave cadastrada.
pub async fn unlock(d: &Daemon, pin: Option<String>) -> MethodResult {
    let (data_dir, open) = {
        let s = d.session.lock().await;
        (s.data_dir.clone(), s.accounts.keys().cloned().collect::<Vec<_>>())
    };
    let candidates: Vec<DeviceFile> = accounts::load_all(&data_dir)
        .into_iter()
        .filter(|x| !open.contains(&x.account_id) && !methods(&x.key_record).is_empty())
        .collect();
    if candidates.is_empty() {
        return Err(err(codes::NOT_FOUND, "nenhuma chave de segurança cadastrada neste dispositivo"));
    }
    let now = now_ms();
    let ready: Vec<DeviceFile> = candidates.into_iter().filter(|x| !password_due(x.password_used_at, now)).collect();
    if ready.is_empty() {
        return Err(err(
            codes::PASSWORD_REQUIRED,
            "faz 14 dias que a senha mestra não é usada neste dispositivo: destrave com ela desta vez, para não esquecê-la",
        ));
    }
    let mut opened = Vec::new();
    let mut last = None;
    for device in ready {
        let (auth, list, id, pin) =
            (d.authenticator.clone(), methods(&device.key_record), device.account_id.clone(), pin.clone());
        let (method, secret) = match blocking(move || fido::hmac_secret(&*auth, &id, &list, pin)).await {
            Ok(r) => r,
            // A chave tocada pode ser de outra conta deste dispositivo.
            Err(e) => {
                last = Some(fido_error(e));
                continue;
            }
        };
        let kek = fido::kek(&secret, &device.account_id, &method.method_id());
        let Ok(unlocked) = unlock_with_method(&device.key_record, &method.method_id(), &kek) else {
            last = Some(err(codes::UNLOCK_FAILED, "esta chave não abre mais o cofre: ela foi removida"));
            continue;
        };
        let cache = Cache::open(&accounts::account_dir(&data_dir, &device.account_id).join("cache.db"))
            .map_err(|e| err(codes::INTERNAL, e.to_string()))?;
        opened.push(OpenAccount::open(device, unlocked, cache));
    }
    if opened.is_empty() {
        return Err(last.unwrap_or_else(|| err(codes::UNLOCK_FAILED, "nenhuma conta destravada")));
    }
    let mut s = d.session.lock().await;
    let ids: Vec<String> = opened.iter().map(|a| a.device.account_id.clone()).collect();
    for acc in opened {
        s.accounts.insert(acc.device.account_id.clone(), acc);
    }
    d.finish_unlock(&mut s, ids)
}

/// O que é preciso para falar com o servidor de uma conta sem segurar a sessão.
struct Remote {
    account_id: String,
    device: DeviceFile,
    client: SecureClient,
    token: String,
    origin: String,
}

async fn remote(d: &Daemon, p: &Value) -> Result<Remote, MethodError> {
    let (device, token) = {
        let s = d.session.lock().await;
        let acc = pick_account(&s, p)?;
        let token = acc.device.session_token(&acc.unlocked).map_err(|e| err(codes::INTERNAL, e.to_string()))?;
        (acc.device.clone(), token)
    };
    let key = device.server_key().map_err(|e| err(codes::INTERNAL, e.to_string()))?;
    let (client, _) = SecureClient::connect(&device.server_url, &key, now_ms())
        .await
        .map_err(|e| err(codes::UNAVAILABLE, format!("servidor inacessível: {e}")))?;
    let (_, origin) =
        fido::relying_party(&device.server_url).ok_or_else(|| err(codes::INTERNAL, "endereço do servidor inválido"))?;
    Ok(Remote { account_id: device.account_id.clone(), device, client, token, origin })
}

impl Remote {
    async fn account(&self) -> Result<AccountResponse, MethodError> {
        let r = self.client.http().get(self.client.url("/v1/account")).bearer_auth(&self.token).send().await;
        r.and_then(|r| r.error_for_status())
            .map_err(|e| err(codes::UNAVAILABLE, e.to_string()))?
            .json()
            .await
            .map_err(|e| err(codes::SYNC, e.to_string()))
    }

    async fn post<B: serde::Serialize>(&self, path: &str, body: &B) -> Result<reqwest::Response, MethodError> {
        let r = self.client.http().post(self.client.url(path)).bearer_auth(&self.token).json(body).send().await;
        let r = r.map_err(|e| err(codes::UNAVAILABLE, e.to_string()))?;
        if r.status().is_success() {
            Ok(r)
        } else {
            let status = r.status();
            Err(err(codes::SYNC, format!("o servidor recusou ({status}): {}", r.text().await.unwrap_or_default())))
        }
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

/// Depois de um sync: grava os registros adotados e, se a chave de conta
/// mudou em outro dispositivo, descarta o desbloqueio rápido (ele guardava a
/// chave antiga).
pub fn after_sync(s: &mut Session) {
    let data_dir = s.data_dir.clone();
    let mut rotated = false;
    for acc in s.accounts.values_mut() {
        if let Some(r) = acc.record_changed.take() {
            rotated |= r;
            if let Err(e) = accounts::save(&data_dir, &acc.device) {
                tracing::error!(%e, "falha ao gravar o registro de chaves");
            }
        }
    }
    if rotated {
        s.quick = None;
    }
}

/// Publica um registro alterado por este dispositivo, assinado pela conta.
async fn publish(
    r: &Remote,
    record: &AccountKeyRecord,
    sign: &omapasswd_core::crypto::sign::SigningSecretKey,
) -> Result<(), MethodError> {
    let bytes = serde_json::to_vec(record).expect("serializa");
    let signature = sign_key_record(&bytes, sign).map_err(|e| err(codes::INTERNAL, e.to_string()))?;
    r.post("/v1/account/key-record", &KeyRecordUpdate { key_record: bytes, signature }).await?;
    Ok(())
}

/// Lista para as configurações: senha, chaves e se o segundo fator é exigido.
pub async fn list(d: &Daemon, p: &Value) -> MethodResult {
    let r = remote(d, p).await;
    let me = match &r {
        Ok(r) => r.account().await.ok(),
        Err(_) => None,
    };
    let mut s = d.session.lock().await;
    let acc = super::session::pick_account_mut(&mut s, p)?;
    if let Some(me) = &me
        && adopt_record(acc, me).is_some()
    {
        acc.record_changed.get_or_insert(false);
    }
    let keys: Vec<Value> = methods(&acc.device.key_record)
        .iter()
        .map(|m| json!({ "method_id": m.method_id(), "name": m.name, "created_at": m.created_at }))
        .collect();
    let out = json!({
        "account_id": acc.device.account_id,
        "keys": keys,
        "require_second_factor": me.as_ref().map(|m| m.require_second_factor),
        "password_used_at": acc.device.password_used_at,
        "reader": status(d, &s.data_dir.clone()),
    });
    after_sync(&mut s);
    Ok(out)
}

#[derive(Deserialize)]
struct AddParams {
    name: String,
    #[serde(default)]
    pin: Option<String>,
}

/// `security_keys.add {name, pin}`: dois toques, um para criar a credencial
/// (cadastrada também como segundo fator no servidor) e outro para o
/// `hmac-secret` que embrulha a chave de conta.
pub async fn add(d: &Daemon, p: &Value) -> MethodResult {
    let params: AddParams = serde_json::from_value(p.clone()).map_err(|e| err(codes::INVALID_PARAMS, e.to_string()))?;
    let name = params.name.trim().to_owned();
    if name.is_empty() {
        return Err(err(codes::INVALID_PARAMS, "dê um nome à chave"));
    }
    let r = remote(d, p).await?;
    let challenge: SecondFactorChallenge = r
        .post("/v1/account/second-factor/register", &SecondFactorStart { name: name.clone() })
        .await?
        .json()
        .await
        .map_err(|e| err(codes::SYNC, e.to_string()))?;
    let (auth, options, origin, pin) =
        (d.authenticator.clone(), challenge.options.clone(), r.origin.clone(), params.pin.clone());
    let (cred, rp_id, response) =
        blocking(move || fido::register_credential(&*auth, &options, &origin, pin)).await.map_err(fido_error)?;
    let method = Fido2Method { credential_id: cred.credential_id, rp_id, name: name.clone(), created_at: now_ms() };
    let (auth, id, list, pin) = (d.authenticator.clone(), r.account_id.clone(), vec![method.clone()], params.pin);
    let (_, secret) = blocking(move || fido::hmac_secret(&*auth, &id, &list, pin)).await.map_err(fido_error)?;
    r.post(
        "/v1/account/second-factor/register/finish",
        &SecondFactorAnswer { challenge_id: challenge.challenge_id, credential: response },
    )
    .await?;
    let me = r.account().await?;

    let mut s = d.session.lock().await;
    let data_dir = s.data_dir.clone();
    let acc = s.accounts.get_mut(&r.account_id).ok_or_else(|| err(codes::LOCKED, "a conta travou"))?;
    adopt_record(acc, &me);
    if unlock_with_account_key(&acc.device.key_record, acc.unlocked.account_key.clone()).is_err() {
        return Err(err(
            codes::UNLOCK_FAILED,
            "a chave de conta foi trocada em outro dispositivo: trave e destrave com a senha mestra antes de cadastrar a chave",
        ));
    }
    let kek = fido::kek(&secret, &r.account_id, &method.method_id());
    let next = add_fido2_method(&acc.device.key_record, &acc.unlocked, method.clone(), &kek)
        .map_err(|e| err(codes::INTERNAL, e.to_string()))?;
    publish(&r, &next, &acc.unlocked.private.sign).await?;
    acc.device.key_record = next;
    accounts::save(&data_dir, &acc.device).map_err(|e| err(codes::INTERNAL, e.to_string()))?;
    Ok(json!({ "method_id": method.method_id(), "name": name }))
}

#[derive(Deserialize)]
struct Keep {
    method_id: String,
    #[serde(default)]
    pin: Option<String>,
}

#[derive(Deserialize)]
struct RemoveParams {
    method_id: String,
    password: String,
    /// Outras chaves que continuam valendo: cada uma é tocada de novo.
    #[serde(default)]
    keep: Vec<Keep>,
}

/// `security_keys.remove {method_id, password, keep}`: troca a chave de conta
/// e embrulha a nova só para a senha e as chaves em `keep`. A chave removida
/// deixa de destravar em todos os dispositivos, mesmo com cópias antigas do
/// registro, e sai também do segundo fator no servidor.
pub async fn remove(d: &Daemon, p: &Value) -> MethodResult {
    let params: RemoveParams =
        serde_json::from_value(p.clone()).map_err(|e| err(codes::INVALID_PARAMS, e.to_string()))?;
    if params.method_id == PASSWORD_METHOD {
        return Err(err(codes::INVALID_PARAMS, "a senha mestra não pode ser removida"));
    }
    let r = remote(d, p).await?;
    let me = r.account().await?;
    let record = {
        let mut s = d.session.lock().await;
        let acc = s.accounts.get_mut(&r.account_id).ok_or_else(|| err(codes::LOCKED, "a conta travou"))?;
        if adopt_record(acc, &me).is_some() {
            acc.record_changed.get_or_insert(false);
        }
        acc.device.key_record.clone()
    };
    let all = methods(&record);
    if !all.iter().any(|m| m.method_id() == params.method_id) {
        return Err(err(codes::NOT_FOUND, "chave de segurança não cadastrada"));
    }

    // A senha de novo: ela é um dos métodos que recebem a chave de conta nova.
    let (password, sk, rec) = (SecretString::from(params.password), r.device.secret_key.clone(), record.clone());
    let auk = blocking(move || {
        let sk = SecretKey::parse(&sk).ok()?;
        let derived = kdf::derive(&password, &sk, &rec.kdf_salt, &rec.kdf_params, rec.account_id.as_bytes()).ok()?;
        unlock_with_method(&rec, PASSWORD_METHOD, &derived.auk).ok()?;
        Some(derived.auk)
    })
    .await
    .ok_or_else(|| err(codes::UNLOCK_FAILED, "senha mestra incorreta"))?;

    let mut kept = Vec::new();
    for k in params.keep.iter().filter(|k| k.method_id != params.method_id) {
        let m = all
            .iter()
            .find(|m| m.method_id() == k.method_id)
            .cloned()
            .ok_or_else(|| err(codes::NOT_FOUND, "chave a manter não cadastrada"))?;
        let (auth, id, list, pin) = (d.authenticator.clone(), r.account_id.clone(), vec![m.clone()], k.pin.clone());
        let (_, secret) = blocking(move || fido::hmac_secret(&*auth, &id, &list, pin)).await.map_err(fido_error)?;
        kept.push((m.method_id(), fido::kek(&secret, &r.account_id, &m.method_id())));
    }

    let mut s = d.session.lock().await;
    let data_dir = s.data_dir.clone();
    let acc = s.accounts.get_mut(&r.account_id).ok_or_else(|| err(codes::LOCKED, "a conta travou"))?;
    if acc.device.key_record != record {
        return Err(err(codes::SYNC, "as chaves mudaram em outro dispositivo enquanto isso: tente de novo"));
    }
    let mut remaining: Vec<(&str, &omapasswd_core::crypto::SymmetricKey)> = vec![(PASSWORD_METHOD, &auk)];
    remaining.extend(kept.iter().map(|(id, k)| (id.as_str(), k)));
    let (next, rotated) =
        rotate_account_key(&record, &acc.unlocked, &remaining).map_err(|e| err(codes::INTERNAL, e.to_string()))?;
    publish(&r, &next, &acc.unlocked.private.sign).await?;
    acc.device.key_record = next;
    acc.unlocked = rotated;
    acc.record_changed = None;
    accounts::save(&data_dir, &acc.device).map_err(|e| err(codes::INTERNAL, e.to_string()))?;
    if s.quick_enabled {
        let ttl = s.quick_ttl;
        s.quick = super::quick::QuickUnlock::new(s.accounts.values().map(|a| (&a.device, &a.unlocked)), ttl);
    }
    drop(s);

    // As chaves que saíram também deixam de valer como segundo fator.
    let kept_ids: Vec<&str> = kept.iter().map(|(id, _)| id.as_str()).collect();
    let mut removed = Vec::new();
    for m in all.iter().filter(|m| !kept_ids.contains(&m.method_id().as_str())) {
        let url =
            r.client.url(&format!("/v1/account/second-factor/{}", omapasswd_proto::b64::encode(&m.credential_id)));
        let res = r.client.http().delete(url).bearer_auth(&r.token).send().await;
        if let Err(e) = res.and_then(|x| if x.status() == 404 { Ok(x) } else { x.error_for_status() }) {
            tracing::warn!(%e, "falha ao remover o segundo fator no servidor");
        }
        removed.push(m.method_id());
    }
    Ok(json!({ "removed": removed, "kept": kept_ids }))
}

/// `security_keys.require {required}`: exige a chave para registrar dispositivos.
pub async fn require(d: &Daemon, p: &Value) -> MethodResult {
    let required = p.get("required").and_then(Value::as_bool).unwrap_or(true);
    let r = remote(d, p).await?;
    r.post("/v1/account/second-factor/require", &SecondFactorRequire { required }).await?;
    Ok(json!({ "required": required }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn password_is_due_after_fourteen_days() {
        let day = 24 * 60 * 60 * 1000;
        let used = 1_700_000_000_000;
        assert!(!password_due(used, used));
        assert!(!password_due(used, used + 13 * day));
        assert!(!password_due(used, used + 14 * day - 1));
        assert!(password_due(used, used + 14 * day));
        // Nunca usada neste dispositivo (arquivo antigo): exige.
        assert!(password_due(0, used));
    }
}
