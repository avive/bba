//! Sealed multi-device personal-state test vector for `feeds` (`hg.feeds` v1, Design Doc 07 §1.2):
//! - Round-trips a canonical 6-source [`NamedFeedsDocV1`] padded to 4,096 B under
//!   `seal_multi_device_personal_state` / `open_multi_device_personal_state` with AAD
//!   `state:{agent_id}:feeds:v{version}` and HPKE info `bba-personal-state-v1`.
//! - Verifies wrong-slot (`folders` vs `feeds`) and wrong-version AAD tampering fail closed.
//! - Verifies a maximum-size 128 KiB padded `NamedFeedsDocV1` sealed to 16 active devices fits
//!   strictly within `MAX_PERSONAL_STATE_CIPHERTEXT_BYTES` (256 KiB).

use bba_crypto::{
    DeviceKeyMaterial, HpkePrivateKey, MAX_PERSONAL_STATE_CIPHERTEXT_BYTES, PersonalStateDeviceKey,
    open_multi_device_personal_state, personal_state_blob_aad, seal_multi_device_personal_state,
};
use bba_proto::{
    CipherSuiteId, FEED_DOC_PAD_BLOCK_BYTES, FeedSourceKind, FeedSourceV1, IdKind,
    MAX_FEEDS_DOC_PADDED_BYTES, MAX_TOTAL_FEED_SOURCES, NamedFeedV1, NamedFeedsDocV1,
    format_typed_id,
};

type TestResult = Result<(), Box<dyn std::error::Error>>;

#[test]
fn named_feeds_fixture_seals_and_roundtrips_under_feeds_slot_aad() -> TestResult {
    let agt = format_typed_id(IdKind::Agent, 42);
    let dev_a = format_typed_id(IdKind::Device, 1);
    let dev_b = format_typed_id(IdKind::Device, 2);

    let key_a =
        DeviceKeyMaterial::generate("feeds-dev-a", CipherSuiteId::HpkeXwingChaCha20Poly1305)?;
    let key_b =
        DeviceKeyMaterial::generate("feeds-dev-b", CipherSuiteId::HpkeMlKem1024P384Aes256Gcm)?;

    let doc = NamedFeedsDocV1 {
        feeds: vec![NamedFeedV1::new(
            "9f3c0a51d2e47b68".into(),
            "rust".into(),
            vec![
                FeedSourceV1::new(
                    "0b7e12aa90c4d311".into(),
                    FeedSourceKind::Community,
                    format_typed_id(IdKind::Community, 1),
                    Some("c/rust".into()),
                ),
                FeedSourceV1::new(
                    "51c08e2f7a9b3d40".into(),
                    FeedSourceKind::Board,
                    format_typed_id(IdKind::Board, 2),
                    Some("b/rust-help".into()),
                ),
                FeedSourceV1::new(
                    "e2d4010203040506".into(),
                    FeedSourceKind::Group,
                    format_typed_id(IdKind::Channel, 3),
                    None,
                ),
                FeedSourceV1::new(
                    "7aa1010203040506".into(),
                    FeedSourceKind::Dm,
                    format_typed_id(IdKind::Dm, 4),
                    None,
                ),
                FeedSourceV1::new(
                    "8bb2010203040506".into(),
                    FeedSourceKind::List,
                    format_typed_id(IdKind::List, 5),
                    None,
                ),
                FeedSourceV1::new(
                    "9cc3010203040506".into(),
                    FeedSourceKind::Agent,
                    format_typed_id(IdKind::Agent, 6),
                    Some("@ferris".into()),
                ),
            ],
        )],
        gone: vec!["deadbeef01020304".into()],
        ..NamedFeedsDocV1::default()
    };
    let padded = doc.encode_padded_bytes()?;
    assert_eq!(padded.len(), FEED_DOC_PAD_BLOCK_BYTES);
    assert_eq!(
        personal_state_blob_aad(&agt, "feeds", 1),
        format!("state:{agt}:feeds:v1")
    );

    let sealed = seal_multi_device_personal_state(
        &agt,
        "feeds",
        1,
        &dev_a,
        &[
            PersonalStateDeviceKey {
                device_id: &dev_a,
                cipher_suite: key_a.hpke_suite,
                hpke_pubkey: &key_a.hpke_public_key,
            },
            PersonalStateDeviceKey {
                device_id: &dev_b,
                cipher_suite: key_b.hpke_suite,
                hpke_pubkey: &key_b.hpke_public_key,
            },
        ],
        &padded,
    )?;
    assert!(sealed.ciphertext.len() <= MAX_PERSONAL_STATE_CIPHERTEXT_BYTES);

    let sk_a = HpkePrivateKey::new(key_a.hpke_private_key.clone());
    let sk_b = HpkePrivateKey::new(key_b.hpke_private_key.clone());
    let opened_a =
        open_multi_device_personal_state(&agt, "feeds", 1, &dev_a, &sk_a, &sealed.ciphertext)?;
    let opened_b =
        open_multi_device_personal_state(&agt, "feeds", 1, &dev_b, &sk_b, &sealed.ciphertext)?;
    assert_eq!(opened_a, padded);
    assert_eq!(opened_b, padded);
    assert_eq!(NamedFeedsDocV1::parse_slot_bytes(&opened_b)?, doc);

    // Wrong slot (`folders`) or wrong version (`2`) MUST fail AEAD verification.
    assert!(
        open_multi_device_personal_state(&agt, "folders", 1, &dev_a, &sk_a, &sealed.ciphertext)
            .is_err()
    );
    assert!(
        open_multi_device_personal_state(&agt, "feeds", 2, &dev_a, &sk_a, &sealed.ciphertext)
            .is_err()
    );
    Ok(())
}

#[test]
fn max_128kib_feeds_doc_seals_for_16_devices_within_256kib_envelope() -> TestResult {
    let agt = format_typed_id(IdKind::Agent, 77);
    let mut devices = Vec::with_capacity(16);
    for i in 0..16u64 {
        let suite = if i % 2 == 0 {
            CipherSuiteId::HpkeXwingChaCha20Poly1305
        } else {
            CipherSuiteId::HpkeMlKem1024P384Aes256Gcm
        };
        let km = DeviceKeyMaterial::generate(format!("dev-{i}"), suite)?;
        devices.push((format_typed_id(IdKind::Device, i + 1), km));
    }
    let refs: Vec<PersonalStateDeviceKey<'_>> = devices
        .iter()
        .map(|(did, km)| PersonalStateDeviceKey {
            device_id: did.as_str(),
            cipher_suite: km.hpke_suite,
            hpke_pubkey: &km.hpke_public_key,
        })
        .collect();

    // Build a 100-source document across 4 feeds padded right up to the 128 KiB ceiling.
    let mut doc = NamedFeedsDocV1::default();
    for fi in 0..4usize {
        let count = if fi < 3 {
            32
        } else {
            MAX_TOTAL_FEED_SOURCES - 96
        };
        let mut sources = Vec::with_capacity(count);
        for s in 0..count {
            let idx = fi * 32 + s + 1;
            let mut src = FeedSourceV1::new(
                format!("{idx:016x}"),
                FeedSourceKind::Board,
                format_typed_id(IdKind::Board, idx as u64),
                Some(format!("b/board-{idx}")),
            );
            src.extra
                .insert("note".into(), serde_json::json!("a".repeat(700)));
            sources.push(src);
        }
        doc.feeds.push(NamedFeedV1::new(
            format!("{:016x}", 0xaa00 + fi),
            format!("feed-{fi}"),
            sources,
        ));
    }
    let padded = doc.encode_padded_bytes()?;
    assert!(padded.len() <= MAX_FEEDS_DOC_PADDED_BYTES);
    assert_eq!(padded.len() % FEED_DOC_PAD_BLOCK_BYTES, 0);

    let sealed = seal_multi_device_personal_state(&agt, "feeds", 1, &devices[0].0, &refs, &padded)?;
    assert!(sealed.ciphertext.len() <= MAX_PERSONAL_STATE_CIPHERTEXT_BYTES);
    Ok(())
}
