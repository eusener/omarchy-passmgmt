//! X-Wing contra os vetores de teste oficiais do draft
//! (draft-connolly-cfrg-xwing-kem, copiados do crate `x-wing`, MIT/Apache-2.0)
//! e contra a implementação independente do RustCrypto como referência
//! cruzada. Os vetores do X-Wing embutem o ML-KEM-768 completo (geração de
//! chave a partir da semente, encapsulamento e decapsulamento), então também
//! servem de KAT para o ML-KEM do libcrux.

use omapasswd_core::crypto::kem::{XWingCiphertext, XWingPublicKey, XWingSecretKey};
use x_wing::{Decapsulator, KeyExport};

#[derive(serde::Deserialize)]
struct Vector {
    seed: String,
    eseed: String,
    ss: String,
    sk: String,
    pk: String,
    ct: String,
}

fn h(s: &str) -> Vec<u8> {
    hex::decode(s).unwrap()
}

#[test]
fn draft_test_vectors() {
    let vectors: Vec<Vector> =
        serde_json::from_str(include_str!("data/xwing-draft-test-vectors.json")).unwrap();
    assert_eq!(vectors.len(), 3);
    for v in vectors {
        assert_eq!(
            v.seed, v.sk,
            "nos vetores a semente é a própria chave secreta"
        );
        let sk = XWingSecretKey::from_bytes(h(&v.sk).try_into().unwrap());
        let pk = sk.public_key();
        assert_eq!(
            pk.as_bytes().as_slice(),
            h(&v.pk).as_slice(),
            "chave pública"
        );

        let eseed: [u8; 64] = h(&v.eseed).try_into().unwrap();
        let (ct, ss) = pk.encapsulate_deterministic(&eseed);
        assert_eq!(
            ct.as_bytes().as_slice(),
            h(&v.ct).as_slice(),
            "texto cifrado"
        );
        assert_eq!(
            ss.expose().as_slice(),
            h(&v.ss).as_slice(),
            "segredo no encapsulamento"
        );

        let ct = XWingCiphertext::from_bytes(&h(&v.ct)).unwrap();
        assert_eq!(
            sk.decapsulate(&ct).expose().as_slice(),
            h(&v.ss).as_slice(),
            "segredo no decapsulamento"
        );

        // A chave pública também passa pela validação de entrada.
        assert!(XWingPublicKey::from_bytes(&h(&v.pk)).is_ok());
    }
}

#[test]
fn matches_rustcrypto_reference() {
    for i in 0..32u8 {
        let seed = [i.wrapping_mul(37).wrapping_add(1); 32];
        let mut eseed = [0u8; 64];
        for (j, b) in eseed.iter_mut().enumerate() {
            *b = (j as u8) ^ i;
        }

        let ours = XWingSecretKey::from_bytes(seed);
        let theirs = x_wing::DecapsulationKey::from(seed);
        let their_pk = theirs.encapsulation_key();
        assert_eq!(
            ours.public_key().as_bytes().as_slice(),
            their_pk.to_bytes().as_slice()
        );

        let (ct, ss) = ours.public_key().encapsulate_deterministic(&eseed);
        let (their_ct, their_ss) = their_pk.encapsulate_deterministic(&eseed.into());
        assert_eq!(ct.as_bytes().as_slice(), their_ct.as_slice());
        assert_eq!(ss.expose().as_slice(), their_ss.as_slice());
    }
}
