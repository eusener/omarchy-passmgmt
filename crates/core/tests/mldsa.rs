//! ML-DSA-65 do libcrux contra a implementação independente do RustCrypto
//! (`ml-dsa`). As duas implementam o FIPS 204, então a mesma semente ξ precisa
//! gerar a mesma chave de verificação, e uma assinatura do libcrux precisa ser
//! aceita pelo RustCrypto (e o contrário).
//!
//! Além da referência cruzada, `nist_acvp_keygen_vectors` confere a geração de
//! chave contra 10 vetores oficiais do NIST ACVP (tests/data).

use libcrux_ml_dsa::ml_dsa_65;
use ml_dsa::{
    EncodedSignature, MlDsa65, Seed, Signature, SigningKey, VerifyingKey,
    signature::{Keypair, Signer},
};

#[test]
fn same_seed_same_verification_key() {
    for i in 0..16u8 {
        let xi = [i.wrapping_mul(29).wrapping_add(3); 32];
        let ours = ml_dsa_65::generate_key_pair(xi);
        let theirs = SigningKey::<MlDsa65>::from_seed(&Seed::from(xi));
        assert_eq!(
            ours.verification_key.as_slice(),
            theirs.verifying_key().encode().as_slice(),
            "semente {i}"
        );
    }
}

#[test]
fn signatures_verify_across_implementations() {
    let xi = [42u8; 32];
    let ours = ml_dsa_65::generate_key_pair(xi);
    let theirs = SigningKey::<MlDsa65>::from_seed(&Seed::from(xi));
    let msg = b"omapasswd cross-check";
    let ctx = b"member-log";

    // libcrux assina, RustCrypto verifica.
    let sig = ml_dsa_65::sign(&ours.signing_key, msg, ctx, [7; 32]).unwrap();
    let encoded = EncodedSignature::<MlDsa65>::try_from(sig.as_slice()).unwrap();
    let decoded = Signature::<MlDsa65>::decode(&encoded).unwrap();
    assert!(
        theirs
            .verifying_key()
            .verify_with_context(msg, ctx, &decoded)
    );
    assert!(
        !theirs
            .verifying_key()
            .verify_with_context(b"outra", ctx, &decoded)
    );

    // RustCrypto assina (contexto vazio), libcrux verifica.
    let their_sig: Signature<MlDsa65> = theirs.sign(msg);
    let their_bytes: [u8; 3309] = their_sig.encode().as_slice().try_into().unwrap();
    let vk = ml_dsa_65::MLDSA65VerificationKey::new(
        theirs
            .verifying_key()
            .encode()
            .as_slice()
            .try_into()
            .unwrap(),
    );
    assert!(
        ml_dsa_65::verify(
            &vk,
            msg,
            b"",
            &ml_dsa_65::MLDSA65Signature::new(their_bytes)
        )
        .is_ok()
    );
    let _ = VerifyingKey::<MlDsa65>::decode(&theirs.verifying_key().encode());
}

#[derive(serde::Deserialize)]
struct AcvpFile {
    tests: Vec<AcvpKeyGen>,
}

#[derive(serde::Deserialize)]
struct AcvpKeyGen {
    #[serde(rename = "tcId")]
    tc_id: u32,
    seed: String,
    pk: String,
}

/// KAT oficial do NIST (ACVP, ML-DSA.KeyGen_internal): a semente ξ precisa
/// produzir exatamente a chave pública esperada.
#[test]
fn nist_acvp_keygen_vectors() {
    let file: AcvpFile =
        serde_json::from_str(include_str!("data/mldsa65-acvp-keygen.json")).unwrap();
    assert_eq!(file.tests.len(), 10);
    for t in file.tests {
        let seed: [u8; 32] = hex::decode(&t.seed).unwrap().try_into().unwrap();
        let pair = ml_dsa_65::generate_key_pair(seed);
        assert_eq!(
            hex::encode_upper(pair.verification_key.as_slice()),
            t.pk.to_uppercase(),
            "tcId {}",
            t.tc_id
        );
    }
}
