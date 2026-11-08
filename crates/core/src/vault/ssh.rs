//! Chaves SSH no cofre: gerar (Ed25519 ou RSA de 4096 bits), importar chaves
//! OpenSSH (inclusive as protegidas por senha, decifradas na memória, sem
//! tocar o arquivo original) e assinar no formato do protocolo do ssh-agent.

use ssh_encoding::Encode;
use ssh_key::private::RsaKeypair;
use ssh_key::rand_core::OsRng;
use ssh_key::{Algorithm, HashAlg, LineEnding, PrivateKey, PublicKey};

use super::item::SshKey;

/// Pedidos do ssh-agent: assinatura RSA com SHA-256 ou SHA-512.
pub const SSH_AGENT_RSA_SHA2_256: u32 = 2;
pub const SSH_AGENT_RSA_SHA2_512: u32 = 4;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeyType {
    Ed25519,
    Rsa4096,
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum SshError {
    #[error("a chave é protegida por senha: informe a senha da chave")]
    NeedsPassphrase,
    #[error("senha da chave incorreta")]
    WrongPassphrase,
    #[error("chave OpenSSH inválida: {0}")]
    Invalid(String),
    #[error("não suportado: {0}")]
    Unsupported(String),
}

fn to_item(key: &PrivateKey) -> Result<SshKey, SshError> {
    let private = key.to_openssh(LineEnding::LF).map_err(|e| SshError::Invalid(e.to_string()))?;
    let public = key.public_key().to_openssh().map_err(|e| SshError::Invalid(e.to_string()))?;
    Ok(SshKey {
        private_key: private.to_string(),
        public_key: public,
        fingerprint: key.fingerprint(HashAlg::Sha256).to_string(),
        use_in_agent: true,
        allow_forwarding: false,
    })
}

pub fn generate(kind: KeyType, comment: &str) -> Result<SshKey, SshError> {
    let mut key = match kind {
        KeyType::Ed25519 => PrivateKey::random(&mut OsRng, Algorithm::Ed25519),
        KeyType::Rsa4096 => RsaKeypair::random(&mut OsRng, 4096).map(PrivateKey::from),
    }
    .map_err(|e| SshError::Invalid(e.to_string()))?;
    key.set_comment(comment);
    to_item(&key)
}

/// Importa o texto de um arquivo de chave privada OpenSSH.
pub fn import(text: &str, passphrase: Option<&str>) -> Result<SshKey, SshError> {
    let key = PrivateKey::from_openssh(text.trim_start()).map_err(|e| SshError::Invalid(e.to_string()))?;
    let key = if key.is_encrypted() {
        let pass = passphrase.filter(|p| !p.is_empty()).ok_or(SshError::NeedsPassphrase)?;
        key.decrypt(pass).map_err(|_| SshError::WrongPassphrase)?
    } else {
        key
    };
    to_item(&key)
}

/// Importa uma chave de outro gerenciador: OpenSSH, PKCS#8 (`BEGIN PRIVATE
/// KEY`, Ed25519 ou RSA) ou PKCS#1 (`BEGIN RSA PRIVATE KEY`), sem senha.
pub fn import_any(text: &str) -> Result<SshKey, SshError> {
    use rsa::pkcs1::DecodeRsaPrivateKey;
    use rsa::pkcs8::DecodePrivateKey;
    let text = text.trim();
    if text.contains("BEGIN OPENSSH PRIVATE KEY") {
        return import(text, None);
    }
    let invalid = |e: &dyn std::fmt::Display| SshError::Invalid(e.to_string());
    let key = if text.contains("BEGIN RSA PRIVATE KEY") {
        let rsa = rsa::RsaPrivateKey::from_pkcs1_pem(text).map_err(|e| invalid(&e))?;
        PrivateKey::from(RsaKeypair::try_from(rsa).map_err(|e| invalid(&e))?)
    } else if text.contains("BEGIN PRIVATE KEY") {
        if let Ok(rsa) = rsa::RsaPrivateKey::from_pkcs8_pem(text) {
            PrivateKey::from(RsaKeypair::try_from(rsa).map_err(|e| invalid(&e))?)
        } else {
            // PKCS#8 de Ed25519 (RFC 8410): a semente de 32 bytes fecha a estrutura.
            let body: String = text.lines().filter(|l| !l.starts_with("-----")).collect();
            let der = base64::Engine::decode(&base64::engine::general_purpose::STANDARD, body.trim())
                .map_err(|e| invalid(&e))?;
            const PREFIX: [u8; 16] =
                [0x30, 0x2e, 0x02, 0x01, 0x00, 0x30, 0x05, 0x06, 0x03, 0x2b, 0x65, 0x70, 0x04, 0x22, 0x04, 0x20];
            if der.len() != 48 || der[..16] != PREFIX {
                return Err(SshError::Unsupported("formato de chave privada".into()));
            }
            let seed: [u8; 32] = der[16..].try_into().expect("32 bytes");
            PrivateKey::from(ssh_key::private::Ed25519Keypair::from_seed(&seed))
        }
    } else {
        return Err(SshError::Unsupported("formato de chave privada".into()));
    };
    to_item(&key)
}

/// A chave pública no formato do protocolo (o "blob" que o agente lista).
pub fn public_blob(item: &SshKey) -> Result<Vec<u8>, SshError> {
    let key = PublicKey::from_openssh(&item.public_key).map_err(|e| SshError::Invalid(e.to_string()))?;
    key.to_bytes().map_err(|e| SshError::Invalid(e.to_string()))
}

/// Impressão digital `SHA256:…` de uma chave pública no formato do protocolo.
pub fn blob_fingerprint(blob: &[u8]) -> Option<String> {
    PublicKey::from_bytes(blob).ok().map(|k| k.fingerprint(HashAlg::Sha256).to_string())
}

/// Confere a assinatura do servidor sobre o identificador da sessão SSH
/// (extensão `session-bind@openssh.com`): prova que o host de destino
/// informado pelo cliente é mesmo o daquela conexão.
pub fn verify_host_signature(host_key: &[u8], data: &[u8], signature: &[u8]) -> bool {
    use ssh_encoding::Decode;
    use ssh_signature::Verifier;
    let Ok(key) = PublicKey::from_bytes(host_key) else { return false };
    let Ok(sig) = ssh_key::Signature::decode(&mut &signature[..]) else { return false };
    Verifier::verify(key.key_data(), data, &sig).is_ok()
}

pub fn comment(item: &SshKey) -> String {
    PublicKey::from_openssh(&item.public_key).map(|k| k.comment().to_owned()).unwrap_or_default()
}

fn encode_signature(algorithm: &str, sig: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    algorithm.encode(&mut out).expect("vetor");
    sig.encode(&mut out).expect("vetor");
    out
}

/// A chave RSA a partir dos componentes. A conversão do `ssh-key` 0.6.7 usa
/// o primo `p` duas vezes no lugar de `p` e `q`, e falha.
fn rsa_private(kp: &RsaKeypair) -> Result<rsa::RsaPrivateKey, SshError> {
    let big = |m: &ssh_key::Mpint| {
        m.as_positive_bytes().map(rsa::BigUint::from_bytes_be).ok_or_else(|| SshError::Invalid("RSA".into()))
    };
    rsa::RsaPrivateKey::from_components(
        big(&kp.public.n)?,
        big(&kp.public.e)?,
        big(&kp.private.d)?,
        vec![big(&kp.private.p)?, big(&kp.private.q)?],
    )
    .map_err(|e| SshError::Invalid(e.to_string()))
}

/// Assina `data` como o ssh-agent: `string algoritmo, string assinatura`.
pub fn sign(item: &SshKey, data: &[u8], flags: u32) -> Result<Vec<u8>, SshError> {
    use ssh_key::private::KeypairData as K;
    let key = PrivateKey::from_openssh(&item.private_key).map_err(|e| SshError::Invalid(e.to_string()))?;
    match key.key_data() {
        K::Rsa(kp) => {
            use rsa::signature::{SignatureEncoding, Signer};
            let private = rsa_private(kp)?;
            if flags & SSH_AGENT_RSA_SHA2_512 != 0 {
                let sig = rsa::pkcs1v15::SigningKey::<rsa::sha2::Sha512>::new(private).sign(data);
                Ok(encode_signature("rsa-sha2-512", &sig.to_vec()))
            } else if flags & SSH_AGENT_RSA_SHA2_256 != 0 {
                let sig = rsa::pkcs1v15::SigningKey::<rsa::sha2::Sha256>::new(private).sign(data);
                Ok(encode_signature("rsa-sha2-256", &sig.to_vec()))
            } else {
                // ssh-rsa usa SHA-1, que o OpenSSH desativou por padrão.
                Err(SshError::Unsupported("assinatura RSA com SHA-1 (ssh-rsa)".into()))
            }
        }
        _ => {
            use ssh_signature::Signer;
            let sig: ssh_key::Signature = key.try_sign(data).map_err(|e| SshError::Invalid(e.to_string()))?;
            let mut out = Vec::new();
            sig.encode(&mut out).map_err(|e| SshError::Invalid(e.to_string()))?;
            Ok(out)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::process::Command;

    fn keygen_fingerprint(path: &std::path::Path) -> String {
        let out = Command::new("ssh-keygen").arg("-lf").arg(path).output().expect("ssh-keygen");
        String::from_utf8(out.stdout).unwrap().split_whitespace().nth(1).unwrap().to_owned()
    }

    fn keygen(dir: &std::path::Path, name: &str, args: &[&str], passphrase: &str) -> std::path::PathBuf {
        let path = dir.join(name);
        let ok = Command::new("ssh-keygen")
            .args(args)
            .args(["-q", "-C", "ana@exemplo", "-N", passphrase, "-f"])
            .arg(&path)
            .status()
            .unwrap();
        assert!(ok.success());
        path
    }

    #[test]
    fn imports_keys_made_by_ssh_keygen_without_touching_the_file() {
        let dir = tempfile::tempdir().unwrap();
        for (name, args, pass) in [
            ("id_ed25519", &["-t", "ed25519"][..], "senha da chave"),
            ("id_rsa", &["-t", "rsa", "-b", "2048"][..], ""),
            ("id_ecdsa", &["-t", "ecdsa", "-b", "256"][..], ""),
        ] {
            let path = keygen(dir.path(), name, args, pass);
            let before = std::fs::read(&path).unwrap();
            let text = String::from_utf8(before.clone()).unwrap();
            if !pass.is_empty() {
                assert_eq!(import(&text, None), Err(SshError::NeedsPassphrase));
                assert_eq!(import(&text, Some("errada")), Err(SshError::WrongPassphrase));
            }
            let item = import(&text, Some(pass)).unwrap();
            assert_eq!(item.fingerprint, keygen_fingerprint(&path), "{name}");
            assert!(item.public_key.ends_with("ana@exemplo"), "{name}: {}", item.public_key);
            assert!(!item.private_key.contains("aes256"), "guardada sem a senha do arquivo");
            assert_eq!(std::fs::read(&path).unwrap(), before, "arquivo original intacto");
        }
    }

    #[test]
    fn generated_keys_match_ssh_keygen_and_sign() {
        let dir = tempfile::tempdir().unwrap();
        for kind in [KeyType::Ed25519, KeyType::Rsa4096] {
            let item = generate(kind, "omapasswd").unwrap();
            let pubfile = dir.path().join("k.pub");
            std::fs::write(&pubfile, format!("{}\n", item.public_key)).unwrap();
            assert_eq!(item.fingerprint, keygen_fingerprint(&pubfile));
            let public = PublicKey::from_openssh(&item.public_key).unwrap();
            match kind {
                KeyType::Ed25519 => {
                    assert!(item.public_key.starts_with("ssh-ed25519 AAAA"));
                    use ssh_encoding::Decode;
                    use ssh_signature::Verifier;
                    let raw = sign(&item, b"dados", 0).unwrap();
                    let sig = ssh_key::Signature::decode(&mut raw.as_slice()).unwrap();
                    Verifier::verify(public.key_data(), b"dados", &sig).unwrap();
                }
                KeyType::Rsa4096 => {
                    assert!(item.public_key.starts_with("ssh-rsa AAAA"));
                    use ssh_encoding::Decode;
                    use ssh_signature::Verifier;
                    for (flag, alg) in
                        [(SSH_AGENT_RSA_SHA2_256, "rsa-sha2-256"), (SSH_AGENT_RSA_SHA2_512, "rsa-sha2-512")]
                    {
                        let raw = sign(&item, b"dados", flag).unwrap();
                        let sig = ssh_key::Signature::decode(&mut raw.as_slice()).unwrap();
                        assert_eq!(sig.algorithm().as_str(), alg);
                        Verifier::verify(public.key_data(), b"dados", &sig).unwrap();
                    }
                    assert!(matches!(sign(&item, b"dados", 0), Err(SshError::Unsupported(_))));
                }
            }
            assert_eq!(public_blob(&item).unwrap(), public.to_bytes().unwrap());
        }
    }
}
