//! Fluxo de conta comprometida: quando um dispositivo foi roubado ou perdido,
//! ele guarda a Secret Key e uma cópia cifrada do cofre. Este fluxo troca
//! tudo o que a conta tem de secreto e devolve um novo Emergency Kit.
//!
//! 1. Sincroniza, para partir dos logs mais recentes.
//! 2. Gera nova Secret Key, salt, chave de conta e pares de chaves, com a
//!    declaração de troca assinada pela chave antiga e pela nova, e manda ao
//!    servidor, que derruba as outras sessões.
//! 3. Em cada cofre, registra a troca no log de membros (assinada com a chave
//!    antiga). Nos cofres que a conta gerencia, rotaciona a época na mesma
//!    hora; nos outros, o gerente rotaciona no próximo sync dele.
//! 4. Sela de novo o arquivo do dispositivo e emite outro certificado para ele.

use omapasswd_core::crypto::kdf::KdfParams;
use omapasswd_core::crypto::recovery::recover_compromised;
use omapasswd_core::sync::{load_contacts, save_contacts};
use omapasswd_core::vault::members::Permission;
use omapasswd_proto::api::{AccountResponse, KdfParamsDto, KeyChangeRequest};
use omapasswd_proto::ipc::codes;
use secrecy::SecretString;
use serde_json::{Value, json};

use super::accounts::{self, now_ms};
use super::session::{MethodError, MethodResult, OpenAccount};

fn err(code: i64, message: impl Into<String>) -> MethodError {
    MethodError::new(code, message)
}

pub async fn run(
    data_dir: &std::path::Path,
    acc: &mut OpenAccount,
    new_password: &SecretString,
    kdf: KdfParams,
) -> MethodResult {
    let (mut syncer, client, token) = acc.connect().await.map_err(|e| err(codes::UNAVAILABLE, e.message))?;
    syncer.sync(&mut acc.store, now_ms()).await.map_err(|e| err(codes::SYNC, format!("sincronize antes: {e}")))?;

    let me: AccountResponse = client
        .http()
        .get(client.url("/v1/account"))
        .bearer_auth(&token)
        .send()
        .await
        .and_then(|r| r.error_for_status())
        .map_err(|e| err(codes::UNAVAILABLE, e.to_string()))?
        .json()
        .await
        .map_err(|e| err(codes::SYNC, e.to_string()))?;
    let rec = recover_compromised(&acc.unlocked, me.identity_generation, new_password, kdf)
        .map_err(|e| err(codes::INTERNAL, e.to_string()))?;

    let p = rec.record.kdf_params;
    let body = KeyChangeRequest {
        statement: rec.statement.to_bytes(),
        key_record: serde_json::to_vec(&rec.record).expect("serializa"),
        kdf_salt: rec.record.kdf_salt.0.to_vec(),
        kdf_params: KdfParamsDto { memory_kib: p.memory_kib, iterations: p.iterations, parallelism: p.parallelism },
        auth_secret: rec.auth.expose().to_vec(),
    };
    client
        .http()
        .post(client.url("/v1/account/key-change"))
        .bearer_auth(&token)
        .json(&body)
        .send()
        .await
        .and_then(|r| r.error_for_status())
        .map_err(|e| err(codes::SYNC, format!("o servidor recusou a troca de chaves: {e}")))?;

    // A partir daqui a conta já é outra no servidor: os cofres seguem.
    let old = std::mem::replace(&mut acc.unlocked, rec.unlocked);
    let old_sign = old.private.sign.clone();
    let new_public = acc.unlocked.public.clone();
    syncer.set_keys(acc.unlocked.private.sign.clone(), acc.unlocked.private.kem.clone());
    let mut contacts = load_contacts(&acc.store);
    contacts.own_previous_sign_keys.push(old.public.sign.as_bytes().to_vec());
    save_contacts(&acc.store, &contacts).map_err(|e| err(codes::INTERNAL, e.to_string()))?;

    let mut waiting_for_manager = Vec::new();
    let mut failed = Vec::new();
    for vault_id in acc.store.vault_ids() {
        if acc.store.cache().vault(&vault_id).is_ok_and(|v| v.frozen) {
            continue;
        }
        let manages = syncer
            .members(&vault_id)
            .map(|log| log.current().permission(&acc.unlocked.account_id) == Some(Permission::Manage));
        let Some(manages) = manages else { continue };
        let (old_sign, new_public) = (old_sign.clone(), new_public.clone());
        let r = syncer
            .change(&mut acc.store, &vault_id, now_ms(), move |d, key| {
                d.change_keys(&old_sign, &new_public)?;
                if manages {
                    d.rotate(key)?;
                }
                Ok(())
            })
            .await;
        let name = acc.store.vault_name(&vault_id).unwrap_or_else(|_| "Pessoal".into());
        match r {
            Ok(()) if !manages => waiting_for_manager.push(name),
            Ok(()) => {}
            Err(e) => {
                tracing::error!(vault = %vault_id, %e, "falha ao trocar as chaves no cofre");
                failed.push(json!({ "vault": name, "error": e.to_string() }));
            }
        }
    }

    omapasswd_core::app::enroll::rekey_device(
        data_dir,
        &accounts::PlainSealer,
        &client,
        &token,
        &mut acc.device,
        &old,
        &acc.unlocked,
        rec.record,
        &rec.secret_key,
    )
    .await
    .map_err(|e| err(codes::INTERNAL, e.to_string()))?;
    drop(old);

    let mut kit = super::devices::kit(&acc.device)?;
    kit["fresh"] = json!(true);
    kit["compromised"] = json!(true);
    Ok(json!({
        "kit": kit,
        // Cofres de outros gerentes: a rotação fica com eles (automática no sync deles).
        "waiting_for_manager": waiting_for_manager,
        "failed": failed,
    }))
}

/// Parâmetros de `account.compromised`.
#[derive(serde::Deserialize)]
pub struct Params {
    pub password: String,
    pub new_password: String,
    #[serde(default)]
    pub account_id: Option<String>,
}

pub fn parse(p: &Value) -> Result<Params, MethodError> {
    let params: Params = serde_json::from_value(p.clone()).map_err(|e| err(codes::INVALID_PARAMS, e.to_string()))?;
    if params.new_password.chars().count() < 10 {
        return Err(err(codes::INVALID_PARAMS, "a nova senha mestra precisa de pelo menos 10 caracteres"));
    }
    if params.new_password == params.password {
        return Err(err(codes::INVALID_PARAMS, "escolha uma senha mestra diferente da atual"));
    }
    Ok(params)
}
