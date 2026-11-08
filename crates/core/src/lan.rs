//! Comparação de cabeças entre dispositivos da mesma conta na rede local.
//!
//! **Descoberta:** cada dispositivo anuncia `_omapasswd._tcp` com um registro
//! TXT `tag=<hex>`, em que o tag é `HMAC(chave_de_descoberta, janela de 10
//! min)[..8]` e a chave de descoberta vem da chave de conta. Só dispositivos
//! da mesma conta reconhecem o tag; ele muda a cada janela e não leva e-mail
//! nem nome.
//!
//! **Canal:** sobre TCP, mensagens com prefixo de tamanho.
//!
//! ```text
//! A → B: Hello  { certificado de A, chave pública X-Wing efêmera }
//! B → A: Accept { certificado de B, encapsulamento, assinatura de B sobre o transcript }
//! A → B: Confirm{ assinatura de A sobre o transcript }
//! chave = HKDF(segredo X-Wing, transcript)
//! depois: mensagens cifradas (propósito lan-compare) com cabeças e entradas
//! ```
//!
//! Cada certificado é conferido contra a chave de assinatura da conta e a
//! lista de revogações. Nada secreto trafega: só cabeças assinadas pelo
//! servidor e entradas do log, que já são cifradas e assinadas.

use hkdf::Hkdf;
use hmac::{Hmac, KeyInit, Mac};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};
use zeroize::Zeroizing;

use crate::crypto::device::{DeviceCertificate, DeviceRevocation};
use crate::crypto::envelope::Padding;
use crate::crypto::kem::{XWingCiphertext, XWingPublicKey, XWingSecretKey};
use crate::crypto::server_identity::SignedHead;
use crate::crypto::sign::{CompositeSignature, SigningPublicKey, SigningSecretKey};
use crate::crypto::{Envelope, Purpose, SymmetricKey};
use crate::vault::itemlog::ItemEntry;

/// Porta fixa da comparação.
pub const PORT: u16 = 47630;
/// Tipo de serviço DNS-SD.
pub const SERVICE: &str = "_omapasswd._tcp";
/// Duração de uma janela do tag de descoberta.
pub const TAG_WINDOW_MS: i64 = 10 * 60 * 1000;
const MAX_FRAME: usize = 4 * 1024 * 1024;

/// Chave de descoberta derivada de uma chave da conta igual em todos os
/// dispositivos (o daemon passa a chave local, que não muda quando a chave de
/// conta é trocada).
pub fn discovery_key(account_key: &SymmetricKey) -> SymmetricKey {
    let hk = Hkdf::<Sha256>::new(None, account_key.expose());
    let mut out = Zeroizing::new([0u8; 32]);
    hk.expand(b"omapasswd/v1/lan-discovery", out.as_mut()).expect("tamanho fixo");
    SymmetricKey::from_bytes(*out)
}

/// Tag do anúncio para o instante `now`.
pub fn discovery_tag(key: &SymmetricKey, now: i64) -> String {
    let window = now.div_euclid(TAG_WINDOW_MS);
    let mut mac = <Hmac<Sha256> as KeyInit>::new_from_slice(key.expose()).expect("HMAC aceita qualquer chave");
    mac.update(&window.to_be_bytes());
    mac.finalize().into_bytes()[..8].iter().map(|b| format!("{b:02x}")).collect()
}

/// O tag é desta conta (janela atual ou a anterior, por causa do relógio)?
pub fn tag_matches(key: &SymmetricKey, tag: &str, now: i64) -> bool {
    tag == discovery_tag(key, now) || tag == discovery_tag(key, now - TAG_WINDOW_MS)
}

/// Quem este dispositivo é na conversa.
pub struct LocalDevice {
    pub account_id: String,
    pub certificate: DeviceCertificate,
    pub key: SigningSecretKey,
}

/// Como conferir o outro lado.
pub struct Trust<'a> {
    pub account_key: &'a SigningPublicKey,
    pub revocations: &'a [DeviceRevocation],
}

#[derive(Debug, thiserror::Error)]
pub enum LanError {
    #[error("rede: {0}")]
    Io(#[from] std::io::Error),
    #[error("mensagem inválida")]
    Protocol,
    #[error("o outro dispositivo não é desta conta ou foi revogado")]
    Untrusted,
}

#[derive(Serialize, Deserialize)]
enum Handshake {
    Hello { certificate: DeviceCertificate, ephemeral: Vec<u8> },
    Accept { certificate: DeviceCertificate, ciphertext: Vec<u8>, signature: Vec<u8> },
    Confirm { signature: Vec<u8> },
}

/// Mensagens depois do handshake.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum Message {
    Heads(Vec<SignedHead>),
    /// Pede as entradas do log de itens de `vault` em `(from, to]`.
    EntriesRequest {
        vault_id: String,
        from: u64,
        to: u64,
    },
    Entries {
        vault_id: String,
        entries: Vec<ItemEntry>,
    },
    Bye,
}

async fn write_frame<W: AsyncWrite + Unpin>(w: &mut W, bytes: &[u8]) -> Result<(), LanError> {
    w.write_all(&(bytes.len() as u32).to_be_bytes()).await?;
    w.write_all(bytes).await?;
    w.flush().await?;
    Ok(())
}

async fn read_frame<R: AsyncRead + Unpin>(r: &mut R) -> Result<Vec<u8>, LanError> {
    let mut len = [0u8; 4];
    r.read_exact(&mut len).await?;
    let len = u32::from_be_bytes(len) as usize;
    if len > MAX_FRAME {
        return Err(LanError::Protocol);
    }
    let mut buf = vec![0u8; len];
    r.read_exact(&mut buf).await?;
    Ok(buf)
}

fn verify_peer(cert: &DeviceCertificate, local: &LocalDevice, trust: &Trust<'_>) -> Result<SigningPublicKey, LanError> {
    if cert.account_id != local.account_id || cert.device_id == local.certificate.device_id {
        return Err(LanError::Untrusted);
    }
    cert.verify(trust.account_key, &local.account_id, trust.revocations).map_err(|_| LanError::Untrusted)
}

fn transcript(hello: &[u8], cert_b: &DeviceCertificate, ct: &[u8]) -> [u8; 32] {
    let mut h = Sha256::new();
    h.update(b"omapasswd/v1/lan-compare");
    h.update((hello.len() as u32).to_be_bytes());
    h.update(hello);
    let cb = serde_json::to_vec(cert_b).expect("serializa");
    h.update((cb.len() as u32).to_be_bytes());
    h.update(&cb);
    h.update(ct);
    h.finalize().into()
}

fn session_key(ss: &[u8; 32], transcript: &[u8; 32]) -> SymmetricKey {
    let hk = Hkdf::<Sha256>::new(Some(transcript), ss);
    let mut k = Zeroizing::new([0u8; 32]);
    hk.expand(b"omapasswd/v1/lan-compare/key", k.as_mut()).expect("tamanho fixo");
    SymmetricKey::from_bytes(*k)
}

/// Canal estabelecido, cifrado.
pub struct Channel<S> {
    stream: S,
    key: SymmetricKey,
    send_seq: u64,
    recv_seq: u64,
    /// O dispositivo do outro lado.
    pub peer_device: String,
}

impl<S: AsyncRead + AsyncWrite + Unpin> Channel<S> {
    pub async fn send(&mut self, msg: &Message) -> Result<(), LanError> {
        let plain = serde_json::to_vec(msg).expect("serializa");
        let seq = self.send_seq.to_be_bytes();
        let env = Envelope::seal(&self.key, Purpose::LanCompare, &[b"send", &seq], &plain, Padding::None)
            .map_err(|_| LanError::Protocol)?;
        self.send_seq += 1;
        write_frame(&mut self.stream, env.as_bytes()).await
    }

    pub async fn recv(&mut self) -> Result<Message, LanError> {
        let frame = read_frame(&mut self.stream).await?;
        let seq = self.recv_seq.to_be_bytes();
        // O contador impede reenvio e reordenação de mensagens.
        let plain = Envelope::from_bytes(frame)
            .open(&self.key, Purpose::LanCompare, &[b"send", &seq])
            .map_err(|_| LanError::Protocol)?;
        self.recv_seq += 1;
        serde_json::from_slice(&plain).map_err(|_| LanError::Protocol)
    }
}

/// Lado que inicia a conexão.
pub async fn connect<S: AsyncRead + AsyncWrite + Unpin>(
    mut stream: S,
    local: &LocalDevice,
    trust: &Trust<'_>,
) -> Result<Channel<S>, LanError> {
    let eph = XWingSecretKey::generate().map_err(|_| LanError::Protocol)?;
    let hello = serde_json::to_vec(&Handshake::Hello {
        certificate: local.certificate.clone(),
        ephemeral: eph.public_key().as_bytes().to_vec(),
    })
    .expect("serializa");
    write_frame(&mut stream, &hello).await?;
    let Handshake::Accept { certificate, ciphertext, signature } =
        serde_json::from_slice(&read_frame(&mut stream).await?).map_err(|_| LanError::Protocol)?
    else {
        return Err(LanError::Protocol);
    };
    let peer_key = verify_peer(&certificate, local, trust)?;
    let t = transcript(&hello, &certificate, &ciphertext);
    let sig = CompositeSignature::from_bytes(&signature).map_err(|_| LanError::Protocol)?;
    peer_key.verify(Purpose::LanCompare, &t, &sig).map_err(|_| LanError::Untrusted)?;
    let ct = XWingCiphertext::from_bytes(&ciphertext).map_err(|_| LanError::Protocol)?;
    let ss = eph.decapsulate(&ct);
    let my_sig = local.key.sign(Purpose::LanCompare, &t).map_err(|_| LanError::Protocol)?;
    write_frame(
        &mut stream,
        &serde_json::to_vec(&Handshake::Confirm { signature: my_sig.as_bytes().to_vec() }).expect("serializa"),
    )
    .await?;
    Ok(Channel {
        stream,
        key: session_key(ss.expose(), &t),
        send_seq: 0,
        recv_seq: 0,
        peer_device: certificate.device_id,
    })
}

/// Lado que aceita a conexão. `select` escolhe, pela conta declarada no
/// certificado de quem chega, qual dispositivo local responde e com que
/// confiança (um daemon pode ter várias contas abertas).
pub async fn accept<'a, S, F>(mut stream: S, select: F) -> Result<Channel<S>, LanError>
where
    S: AsyncRead + AsyncWrite + Unpin,
    F: FnOnce(&str) -> Option<(&'a LocalDevice, Trust<'a>)>,
{
    let hello = read_frame(&mut stream).await?;
    let Handshake::Hello { certificate: peer_cert, ephemeral } =
        serde_json::from_slice(&hello).map_err(|_| LanError::Protocol)?
    else {
        return Err(LanError::Protocol);
    };
    let (local, trust) = select(&peer_cert.account_id).ok_or(LanError::Untrusted)?;
    let peer_key = verify_peer(&peer_cert, local, &trust)?;
    let eph = XWingPublicKey::from_bytes(&ephemeral).map_err(|_| LanError::Protocol)?;
    let (ct, ss) = eph.encapsulate().map_err(|_| LanError::Protocol)?;
    let t = transcript(&hello, &local.certificate, ct.as_bytes());
    let sig = local.key.sign(Purpose::LanCompare, &t).map_err(|_| LanError::Protocol)?;
    let accept = Handshake::Accept {
        certificate: local.certificate.clone(),
        ciphertext: ct.as_bytes().to_vec(),
        signature: sig.as_bytes().to_vec(),
    };
    write_frame(&mut stream, &serde_json::to_vec(&accept).expect("serializa")).await?;
    let Handshake::Confirm { signature } =
        serde_json::from_slice(&read_frame(&mut stream).await?).map_err(|_| LanError::Protocol)?
    else {
        return Err(LanError::Protocol);
    };
    let sig = CompositeSignature::from_bytes(&signature).map_err(|_| LanError::Protocol)?;
    peer_key.verify(Purpose::LanCompare, &t, &sig).map_err(|_| LanError::Untrusted)?;
    Ok(Channel {
        stream,
        key: session_key(ss.expose(), &t),
        send_seq: 0,
        recv_seq: 0,
        peer_device: peer_cert.device_id,
    })
}

/// Uma rodada de comparação, igual dos dois lados: troca as cabeças
/// assinadas e, onde o outro está adiantado, pede as entradas intermediárias.
/// `entries(vault, from, to)` serve as entradas deste dispositivo em `(from, to]`.
pub async fn compare_session<S, F>(
    ch: &mut Channel<S>,
    server_key: &SigningPublicKey,
    mine: &[SignedHead],
    entries: F,
) -> Result<Vec<(String, crate::vault::fork::Comparison)>, LanError>
where
    S: AsyncRead + AsyncWrite + Unpin,
    F: Fn(&str, u64, u64) -> Vec<ItemEntry>,
{
    use crate::vault::fork::{Comparison, compare};
    ch.send(&Message::Heads(mine.to_vec())).await?;
    let Message::Heads(theirs) = ch.recv().await? else { return Err(LanError::Protocol) };
    let pair = |vault: &str| -> Option<(&SignedHead, &SignedHead)> {
        let m = mine.iter().find(|h| h.vault_id == vault && h.log == "items")?;
        let t = theirs.iter().find(|h| h.vault_id == vault && h.log == "items")?;
        Some((m, t))
    };
    let mut results = Vec::new();
    let mut requests = Vec::new();
    for my in mine.iter().filter(|h| h.log == "items") {
        let Some((m, t)) = pair(&my.vault_id) else { continue };
        match compare(server_key, m, t, None) {
            Ok(Comparison::NeedEntries { from, to }) => {
                if t.seq > m.seq {
                    requests.push((my.vault_id.clone(), from, to));
                }
                // Se eu estou adiantado, o outro lado pede e decide.
            }
            Ok(c) => results.push((my.vault_id.clone(), c)),
            Err(_) => return Err(LanError::Untrusted),
        }
    }
    for (vault_id, from, to) in &requests {
        ch.send(&Message::EntriesRequest { vault_id: vault_id.clone(), from: *from, to: *to }).await?;
    }
    ch.send(&Message::Bye).await?;
    let mut pending = requests.len();
    let mut peer_done = false;
    while pending > 0 || !peer_done {
        match ch.recv().await? {
            Message::EntriesRequest { vault_id, from, to } => {
                let list = entries(&vault_id, from, to);
                ch.send(&Message::Entries { vault_id, entries: list }).await?;
            }
            Message::Entries { vault_id, entries: list } => {
                pending = pending.saturating_sub(1);
                if let Some((m, t)) = pair(&vault_id) {
                    match compare(server_key, m, t, Some(&list)) {
                        Ok(c) => results.push((vault_id, c)),
                        Err(_) => return Err(LanError::Untrusted),
                    }
                }
            }
            Message::Bye => peer_done = true,
            Message::Heads(_) => return Err(LanError::Protocol),
        }
    }
    Ok(results)
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Fixture {
        account: SigningSecretKey,
        a: LocalDevice,
        b: LocalDevice,
    }

    fn device(account: &SigningSecretKey, id: &str) -> LocalDevice {
        let key = SigningSecretKey::generate().unwrap();
        let certificate = DeviceCertificate::issue(account, "acct", id, &key.public_key(), 1).unwrap();
        LocalDevice { account_id: "acct".into(), certificate, key }
    }

    fn fixture() -> Fixture {
        let account = SigningSecretKey::generate().unwrap();
        let a = device(&account, "desktop");
        let b = device(&account, "notebook");
        Fixture { account, a, b }
    }

    #[test]
    fn discovery_tag_rotates_and_is_account_specific() {
        let k = SymmetricKey::from_bytes([1; 32]);
        let other = SymmetricKey::from_bytes([2; 32]);
        let t = 1_000_000_000_000;
        let tag = discovery_tag(&discovery_key(&k), t);
        assert_eq!(tag.len(), 16);
        assert!(tag_matches(&discovery_key(&k), &tag, t + 60_000));
        assert!(tag_matches(&discovery_key(&k), &tag, t + TAG_WINDOW_MS), "aceita a janela anterior");
        assert_ne!(tag, discovery_tag(&discovery_key(&k), t + 2 * TAG_WINDOW_MS), "muda com o tempo");
        assert!(!tag_matches(&discovery_key(&other), &tag, t), "outra conta não reconhece");
    }

    #[tokio::test]
    async fn legit_peers_exchange_messages() {
        let f = fixture();
        let pk = f.account.public_key();
        let (sa, sb) = tokio::io::duplex(1 << 16);
        let trust = Trust { account_key: &pk, revocations: &[] };
        let (ca, cb) = tokio::join!(
            connect(sa, &f.a, &trust),
            accept(sb, |_| Some((&f.b, Trust { account_key: &pk, revocations: &[] })))
        );
        let (mut ca, mut cb) = (ca.unwrap(), cb.unwrap());
        assert_eq!(ca.peer_device, "notebook");
        assert_eq!(cb.peer_device, "desktop");
        ca.send(&Message::EntriesRequest { vault_id: "v".into(), from: 1, to: 3 }).await.unwrap();
        assert_eq!(cb.recv().await.unwrap(), Message::EntriesRequest { vault_id: "v".into(), from: 1, to: 3 });
        cb.send(&Message::Bye).await.unwrap();
        assert_eq!(ca.recv().await.unwrap(), Message::Bye);
    }

    #[tokio::test]
    async fn compare_session_finds_extension_and_fork() {
        use crate::crypto::server_identity::ServerIdentity;
        use crate::vault::fork::Comparison;
        use crate::vault::itemlog::ItemChange;
        use crate::vault::members::tests::Person;
        let f = fixture();
        let pk = f.account.public_key();
        let server = ServerIdentity::generate().unwrap();
        let ana = Person::new("ana");
        let entry = |seq: u64, prev: [u8; 32], item: &str| {
            let change = ItemChange {
                vault_id: "v".into(),
                item_id: item.into(),
                rev: 1,
                epoch: 0,
                author: "ana".into(),
                timestamp: 0,
                deleted: false,
                conflict: false,
                envelope: item.as_bytes().to_vec(),
            };
            ItemEntry::sign(&ana.key, &change, seq, prev).unwrap()
        };
        let e1 = entry(1, [0; 32], "a");
        let e2 = entry(2, e1.hash(), "b");
        let e3 = entry(3, e2.hash(), "c");
        let head = |e: &ItemEntry| server.sign_head("v", "items", e.seq, &e.hash(), 1).unwrap();
        let laptop_entries = [e1.clone(), e2.clone(), e3.clone()];
        let (h1, h3) = ([head(&e1)], [head(&e3)]);

        // Desktop em e1, notebook em e3: o desktop pede e2..e3 e confere a extensão.
        let (sa, sb) = tokio::io::duplex(1 << 20);
        let trust = Trust { account_key: &pk, revocations: &[] };
        let (ca, cb) = tokio::join!(
            connect(sa, &f.a, &trust),
            accept(sb, |_| Some((&f.b, Trust { account_key: &pk, revocations: &[] })))
        );
        let (mut ca, mut cb) = (ca.unwrap(), cb.unwrap());
        let skey = server.public_key();
        let (ra, rb) = tokio::join!(
            compare_session(&mut ca, &skey, &h1, |_, _, _| vec![]),
            compare_session(&mut cb, &skey, &h3, |_, from, to| {
                laptop_entries.iter().filter(|e| e.seq > from && e.seq <= to).cloned().collect()
            })
        );
        assert_eq!(ra.unwrap(), vec![("v".to_owned(), Comparison::Consistent)]);
        assert!(rb.unwrap().is_empty(), "quem está adiantado deixa o outro decidir");

        // Fork: mesma sequência, hashes diferentes.
        let forked = entry(1, [0; 32], "outro");
        let hf = [head(&forked)];
        let (sa, sb) = tokio::io::duplex(1 << 20);
        let (ca, cb) = tokio::join!(
            connect(sa, &f.a, &trust),
            accept(sb, |_| Some((&f.b, Trust { account_key: &pk, revocations: &[] })))
        );
        let (mut ca, mut cb) = (ca.unwrap(), cb.unwrap());
        let (ra, _rb) = tokio::join!(
            compare_session(&mut ca, &skey, &h1, |_, _, _| vec![]),
            compare_session(&mut cb, &skey, &hf, |_, _, _| vec![])
        );
        assert!(matches!(ra.unwrap().as_slice(), [(_, Comparison::Fork(_))]));
    }

    #[tokio::test]
    async fn revoked_or_foreign_devices_are_refused() {
        let f = fixture();
        let pk = f.account.public_key();
        let revoked = vec![DeviceRevocation::issue(&f.account, "acct", "notebook", 2).unwrap()];
        let (sa, sb) = tokio::io::duplex(1 << 16);
        let trust_a = Trust { account_key: &pk, revocations: &revoked };
        let trust_b = Trust { account_key: &pk, revocations: &[] };
        let (ca, _cb) = tokio::join!(connect(sa, &f.a, &trust_a), accept(sb, |_| Some((&f.b, trust_b))));
        assert!(matches!(ca, Err(LanError::Untrusted)), "notebook revogado");

        // Dispositivo de outra conta.
        let other = SigningSecretKey::generate().unwrap();
        let stranger = LocalDevice { account_id: "acct".into(), ..device(&other, "intruso") };
        let (sa, sb) = tokio::io::duplex(1 << 16);
        let trust = Trust { account_key: &pk, revocations: &[] };
        let (_ca, cb) = tokio::join!(
            connect(sa, &stranger, &trust),
            accept(sb, |_| Some((&f.b, Trust { account_key: &pk, revocations: &[] })))
        );
        assert!(matches!(cb, Err(LanError::Untrusted)));
    }
}
