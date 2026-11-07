//! Comandos de administração (`omapasswd-server admin …`), executados no
//! servidor, por exemplo com `docker compose exec server omapasswd-server admin
//! invite create`. Nenhum deles lê ou decifra dados das contas: o
//! administrador vê e-mails, datas e uso de armazenamento, nada mais.

use std::fmt::Write as _;

use deadpool_postgres::Pool;

use crate::error::ApiError;
use crate::invites;

pub const USAGE: &str = "\
uso: omapasswd-server admin <comando>

  invite create [--ttl 7d] [--note TEXTO]   gera um convite de uso único
  invite revoke CÓDIGO                      revoga um convite não usado
  account list                              lista contas (e-mail, criação, armazenamento)
  account disable E-MAIL|ID                 impede login e sincronização
  account enable E-MAIL|ID                  reativa uma conta desativada
  account delete E-MAIL|ID --yes            apaga a conta e os cofres só dela
  identity show                             impressão digital da chave do servidor
  identity rotate                           troca a chave (assinada pela anterior)";

#[derive(Debug, thiserror::Error)]
pub enum AdminError {
    #[error("{0}")]
    Usage(String),
    #[error("conta não encontrada: {0}")]
    NoSuchAccount(String),
    #[error(transparent)]
    Api(#[from] ApiError),
    #[error("banco: {0}")]
    Db(String),
}

impl From<tokio_postgres::Error> for AdminError {
    fn from(e: tokio_postgres::Error) -> Self {
        AdminError::Db(e.to_string())
    }
}

impl From<deadpool_postgres::PoolError> for AdminError {
    fn from(e: deadpool_postgres::PoolError) -> Self {
        AdminError::Db(e.to_string())
    }
}

/// Interpreta durações como `30m`, `12h`, `7d`.
pub fn parse_duration(s: &str) -> Option<u64> {
    let (n, unit) = s.split_at(s.find(|c: char| !c.is_ascii_digit())?);
    let n: u64 = n.parse().ok()?;
    match unit {
        "s" => Some(n),
        "m" => Some(n * 60),
        "h" => Some(n * 3600),
        "d" => Some(n * 86_400),
        _ => None,
    }
}

/// Executa um comando de administração e devolve o texto a imprimir.
pub async fn run(
    pool: &Pool,
    args: &[String],
    public_url: Option<&str>,
) -> Result<String, AdminError> {
    let a: Vec<&str> = args.iter().map(String::as_str).collect();
    let client = pool.get().await?;
    match a.as_slice() {
        ["invite", "create", rest @ ..] => {
            let mut ttl = 7 * 86_400;
            let mut note = String::new();
            let mut it = rest.iter();
            while let Some(flag) = it.next() {
                match *flag {
                    "--ttl" => {
                        let v = it.next().ok_or_else(|| {
                            AdminError::Usage("--ttl precisa de um valor (ex.: 7d)".into())
                        })?;
                        ttl = parse_duration(v)
                            .ok_or_else(|| AdminError::Usage(format!("duração inválida: {v}")))?;
                    }
                    "--note" => note = it.next().map(|s| s.to_string()).unwrap_or_default(),
                    other => return Err(AdminError::Usage(format!("opção desconhecida: {other}"))),
                }
            }
            let code = invites::create(&client, ttl, &note).await?;
            let mut out = format!("Convite: {code}\nVálido por: {}\n", human_duration(ttl));
            if let Some(url) = public_url {
                let _ = writeln!(
                    out,
                    "Link de cadastro: omapasswd://join?server={}&invite={code}",
                    url.trim_end_matches('/')
                );
            }
            Ok(out)
        }
        ["invite", "revoke", code] => {
            if invites::revoke(&client, code).await? {
                Ok("Convite revogado.\n".into())
            } else {
                Err(AdminError::Usage(
                    "convite inexistente, já usado ou já revogado".into(),
                ))
            }
        }
        ["account", "list"] => {
            let rows = client
                .query(
                    "SELECT a.email, to_char(a.created_at, 'YYYY-MM-DD'), a.disabled_at IS NOT NULL,
                            COALESCE((SELECT sum(octet_length(i.envelope)) FROM item_log i JOIN vaults v ON v.vault_id = i.vault_id
                                      WHERE v.created_by = a.account_id), 0)
                          + COALESCE((SELECT sum(t.size) FROM attachments t JOIN vaults v ON v.vault_id = t.vault_id
                                      WHERE v.created_by = a.account_id), 0)
                     FROM accounts a ORDER BY a.created_at",
                    &[],
                )
                .await?;
            let mut out = format!(
                "{:<40} {:<10} {:>12}  {}\n",
                "E-MAIL", "CRIADA", "ARMAZENAM.", "ESTADO"
            );
            for r in &rows {
                let bytes: rust_decimal_free::Numeric = r.get(3);
                let _ = writeln!(
                    out,
                    "{:<40} {:<10} {:>12}  {}",
                    r.get::<_, String>(0),
                    r.get::<_, String>(1),
                    human_bytes(bytes.0),
                    if r.get::<_, bool>(2) {
                        "desativada"
                    } else {
                        "ativa"
                    }
                );
            }
            Ok(out)
        }
        ["account", action @ ("disable" | "enable"), who] => {
            let id = resolve(&client, who).await?;
            let sql = if *action == "disable" {
                "UPDATE accounts SET disabled_at = now() WHERE account_id = $1"
            } else {
                "UPDATE accounts SET disabled_at = NULL WHERE account_id = $1"
            };
            client.execute(sql, &[&id]).await?;
            if *action == "disable" {
                client
                    .execute("DELETE FROM sessions WHERE account_id = $1", &[&id])
                    .await?;
            }
            Ok(format!(
                "Conta {}.\n",
                if *action == "disable" {
                    "desativada"
                } else {
                    "reativada"
                }
            ))
        }
        ["account", "delete", who, "--yes"] => {
            let id = resolve(&client, who).await?;
            let (solo, shared) = delete_account(pool, &id).await?;
            Ok(format!(
                "Conta apagada. Cofres removidos: {solo}. Cofres compartilhados que continuam com os outros membros: {shared}.\n"
            ))
        }
        ["account", "delete", _] => Err(AdminError::Usage(
            "apagar uma conta é irreversível; repita com --yes".into(),
        )),
        _ => Err(AdminError::Usage(USAGE.into())),
    }
}

/// Apaga a conta: cofres em que ela é o único membro somem; nos
/// compartilhados ela só sai, e eles continuam com os demais membros.
pub async fn delete_account(pool: &Pool, account_id: &str) -> Result<(u64, u64), AdminError> {
    let mut client = pool.get().await?;
    let tx = client.transaction().await?;
    let solo = tx
        .execute(
            "DELETE FROM vaults v WHERE EXISTS (SELECT 1 FROM vault_members m WHERE m.vault_id = v.vault_id AND m.account_id = $1)
               AND NOT EXISTS (SELECT 1 FROM vault_members m WHERE m.vault_id = v.vault_id AND m.account_id <> $1)",
            &[&account_id],
        )
        .await?;
    let shared = tx
        .execute(
            "DELETE FROM vault_members WHERE account_id = $1",
            &[&account_id],
        )
        .await?;
    tx.execute("DELETE FROM accounts WHERE account_id = $1", &[&account_id])
        .await?;
    tx.commit().await?;
    Ok((solo, shared))
}

async fn resolve(client: &deadpool_postgres::Client, who: &str) -> Result<String, AdminError> {
    let row = client
        .query_opt(
            "SELECT account_id FROM accounts WHERE account_id = $1 OR email = lower($1)",
            &[&who],
        )
        .await?
        .ok_or_else(|| AdminError::NoSuchAccount(who.to_owned()))?;
    Ok(row.get(0))
}

fn human_duration(secs: u64) -> String {
    match secs {
        s if s % 86_400 == 0 => format!("{} dia(s)", s / 86_400),
        s if s % 3600 == 0 => format!("{} hora(s)", s / 3600),
        s => format!("{} minuto(s)", s.div_ceil(60)),
    }
}

fn human_bytes(b: u64) -> String {
    const UNITS: [&str; 5] = ["B", "KB", "MB", "GB", "TB"];
    let mut v = b as f64;
    let mut u = 0;
    while v >= 1024.0 && u < UNITS.len() - 1 {
        v /= 1024.0;
        u += 1;
    }
    if u == 0 {
        format!("{b} B")
    } else {
        format!("{v:.1} {}", UNITS[u])
    }
}

/// Lê `numeric` do PostgreSQL (resultado de `sum`) sem depender de um crate
/// de decimais: o valor é sempre um inteiro não negativo aqui.
mod rust_decimal_free {
    use tokio_postgres::types::{FromSql, Type};

    pub struct Numeric(pub u64);

    impl<'a> FromSql<'a> for Numeric {
        fn from_sql(
            _: &Type,
            raw: &'a [u8],
        ) -> Result<Self, Box<dyn std::error::Error + Sync + Send>> {
            // Formato binário do numeric: ndigits, weight, sign, dscale, dígitos base 10000.
            if raw.len() < 8 {
                return Err("numeric curto".into());
            }
            let ndigits = u16::from_be_bytes([raw[0], raw[1]]) as usize;
            let weight = i16::from_be_bytes([raw[2], raw[3]]);
            let mut value: u64 = 0;
            for i in 0..ndigits {
                let d = u16::from_be_bytes([raw[8 + 2 * i], raw[9 + 2 * i]]) as u64;
                value = value * 10_000 + d;
            }
            let shift = weight as i64 + 1 - ndigits as i64;
            for _ in 0..shift.max(0) {
                value *= 10_000;
            }
            Ok(Numeric(value))
        }

        fn accepts(ty: &Type) -> bool {
            *ty == Type::NUMERIC
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn durations() {
        assert_eq!(parse_duration("7d"), Some(604_800));
        assert_eq!(parse_duration("12h"), Some(43_200));
        assert_eq!(parse_duration("30m"), Some(1800));
        assert_eq!(parse_duration("7x"), None);
        assert_eq!(parse_duration("d"), None);
        assert_eq!(human_duration(604_800), "7 dia(s)");
        assert_eq!(human_bytes(1536), "1.5 KB");
    }
}
