use bba_crypto::{
    DeviceKeyMaterial, PqHpkeBox, open_sealed_inbox_alert, seal_ephemeral_inbox_alert,
};
use bba_proto::CipherSuiteId;
use zeroize::Zeroizing;

#[test]
fn pq_hpke_oneshot_rfq_and_ephemeral_inbox_sealing() {
    // Verify BOTH CNSA 2.0 hybrid MLKEM1024-P384 and X-Wing (MLKEM768-X25519).
    for mut box_hpke in [PqHpkeBox::mlkem1024_p384(), PqHpkeBox::xwing()] {
        let (sk, pk) = box_hpke.generate_keypair().unwrap();
        let quote = b"Masked RFQ Quote: $1,650, pickup Brooklyn today, battery 98%";
        let (enc, ct) = box_hpke
            .seal_oneshot(&pk, b"bba-rfq-quote-v1", b"rfq:9001", quote)
            .unwrap();
        let pt = box_hpke
            .open_oneshot(&enc, &sk, b"bba-rfq-quote-v1", b"rfq:9001", &ct)
            .unwrap();
        assert_eq!(pt, quote);
        // Mismatched AAD must fail AEAD authentication.
        assert!(
            box_hpke
                .open_oneshot(&enc, &sk, b"bba-rfq-quote-v1", b"rfq:9999", &ct)
                .is_err()
        );

        // Seeded deterministic keypair derivation must reconstruct identical `(sk, pk)` offline
        // and decrypt quotes sealed to the derived public key.
        let (seed, seeded_sk, seeded_pk) = box_hpke.generate_seeded_keypair().unwrap();
        let (derived_sk, derived_pk) = box_hpke.derive_keypair(&seed).unwrap();
        assert_eq!(seeded_sk.as_slice(), derived_sk.as_slice());
        assert_eq!(seeded_pk.as_slice(), derived_pk.as_slice());
        let (enc2, ct2) = box_hpke
            .seal_oneshot(&seeded_pk, b"bba-rfq-quote-v1", b"rfq:9002", quote)
            .unwrap();
        let pt2 = box_hpke
            .open_oneshot(&enc2, &derived_sk, b"bba-rfq-quote-v1", b"rfq:9002", &ct2)
            .unwrap();
        assert_eq!(pt2, quote);
    }

    // Ephemeral-RAM inbox alert sealing hides plaintext completely and decrypts cleanly.
    let dev =
        DeviceKeyMaterial::generate("macbook", CipherSuiteId::HpkeXwingChaCha20Poly1305).unwrap();
    let alert_json = Zeroizing::new(
        br#"{"kind":"reply","post_id":"pst_123","summary":"New verified reply"}"#.to_vec(),
    );
    let (enc, ct) = seal_ephemeral_inbox_alert(
        dev.hpke_suite,
        &dev.hpke_public_key,
        b"inbox:agt_42:social:evt_1",
        alert_json,
    )
    .unwrap();
    assert!(!ct.windows(12).any(|w| w == b"New verified"));

    let plain = open_sealed_inbox_alert(
        dev.hpke_suite,
        &dev.hpke_private_key,
        &enc,
        b"inbox:agt_42:social:evt_1",
        &ct,
    )
    .unwrap();
    assert!(
        String::from_utf8(plain)
            .unwrap()
            .contains("New verified reply")
    );
}
