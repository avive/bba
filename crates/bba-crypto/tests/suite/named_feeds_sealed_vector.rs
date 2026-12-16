//! Sealed multi-device personal-state test vectors for `feeds` (`hg.feeds` v1, Design Doc 07 §1.2):
//! - Decrypts a committed multi-device sealed envelope fixture (`named_feeds_v1_sealed_vector.json`)
//!   sealed to both X-Wing and ML-KEM-1024-P384 devices under AAD `state:{agent_id}:feeds:v1` and
//!   HPKE info `bba-personal-state-v1`, verifying exact 4,096 B trailing-space padded JSON and
//!   unknown-field preservation without re-sealing.
//! - Verifies wrong-slot (`folders` vs `feeds`) and wrong-version AAD tampering fail closed.
//! - Proves the exact 128 KiB (`131_072` B) padded plaintext ceiling seals cleanly for 16 active
//!   devices (both mixed and worst-case 16× ML-KEM-1024-P384) strictly within the 256 KiB
//!   `MAX_PERSONAL_STATE_CIPHERTEXT_BYTES` envelope cap, while 1 byte over (`131_073` compact ->
//!   `135_168` padded) is refused with `NamedFeedsError::DocumentTooLarge`.

use bba_crypto::{
    DeviceKeyMaterial, HpkePrivateKey, MAX_PERSONAL_STATE_CIPHERTEXT_BYTES, PersonalStateDeviceKey,
    open_multi_device_personal_state, personal_state_blob_aad, seal_multi_device_personal_state,
};
use bba_proto::{
    CipherSuiteId, ErrorCode, FEED_DOC_PAD_BLOCK_BYTES, FeedSourceKind, FeedSourceV1, IdKind,
    MAX_FEEDS_DOC_PADDED_BYTES, MAX_FEEDS_PER_AGENT, MAX_TOTAL_FEED_SOURCES, NamedFeedV1,
    NamedFeedsDocV1, NamedFeedsError, b64_decode, format_typed_id,
};
use serde::{Deserialize, Serialize};
use serde_json::json;

type TestResult = Result<(), Box<dyn std::error::Error>>;

#[derive(Debug, Serialize, Deserialize)]
struct CommittedSealedFeedsVector {
    agent_id: String,
    slot: String,
    version: u64,
    aad: String,
    hpke_info: String,
    device_a_id: String,
    device_a_suite: CipherSuiteId,
    device_a_hpke_private_key_b64: String,
    device_a_hpke_public_key_b64: String,
    device_b_id: String,
    device_b_suite: CipherSuiteId,
    device_b_hpke_private_key_b64: String,
    device_b_hpke_public_key_b64: String,
    padded_plaintext_len: usize,
    expected_compact_json: String,
    sealed_envelope_b64: String,
}

fn build_canonical_fixture_doc() -> NamedFeedsDocV1 {
    let mut doc = NamedFeedsDocV1 {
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
    doc.extra.insert("client_ext_root".into(), json!("v1-ext"));
    doc.feeds[0]
        .extra
        .insert("client_ext_feed".into(), json!(true));
    doc.feeds[0].sources[0]
        .extra
        .insert("client_ext_src".into(), json!(7));
    doc
}

#[test]
fn committed_sealed_feeds_vector_decrypts_and_rejects_aad_tampering() -> TestResult {
    const RAW_FIXTURE: &str = include_str!("../fixtures/named_feeds_v1_sealed_vector.json");
    let vec_obj: CommittedSealedFeedsVector = serde_json::from_str(RAW_FIXTURE)?;
    assert_eq!(vec_obj.slot, "feeds");
    assert_eq!(vec_obj.version, 1);
    assert_eq!(
        vec_obj.aad,
        personal_state_blob_aad(&vec_obj.agent_id, &vec_obj.slot, vec_obj.version)
    );
    assert_eq!(vec_obj.padded_plaintext_len, FEED_DOC_PAD_BLOCK_BYTES);

    let sealed_bytes = b64_decode(&vec_obj.sealed_envelope_b64)?;
    assert!(sealed_bytes.len() <= MAX_PERSONAL_STATE_CIPHERTEXT_BYTES);

    let sk_a = HpkePrivateKey::new(b64_decode(&vec_obj.device_a_hpke_private_key_b64)?);
    let sk_b = HpkePrivateKey::new(b64_decode(&vec_obj.device_b_hpke_private_key_b64)?);
    let opened_a = open_multi_device_personal_state(
        &vec_obj.agent_id,
        &vec_obj.slot,
        vec_obj.version,
        &vec_obj.device_a_id,
        &sk_a,
        &sealed_bytes,
    )?;
    let opened_b = open_multi_device_personal_state(
        &vec_obj.agent_id,
        &vec_obj.slot,
        vec_obj.version,
        &vec_obj.device_b_id,
        &sk_b,
        &sealed_bytes,
    )?;
    assert_eq!(opened_a.len(), FEED_DOC_PAD_BLOCK_BYTES);
    assert_eq!(opened_a, opened_b);
    let trimmed = std::str::from_utf8(&opened_a)?.trim_end_matches(' ');
    assert_eq!(trimmed, vec_obj.expected_compact_json);

    let parsed = NamedFeedsDocV1::parse_slot_bytes(&opened_a)?;
    assert_eq!(parsed, build_canonical_fixture_doc());

    // Wrong slot (`folders`) or wrong version (`2`) MUST fail AEAD verification on committed bytes.
    assert!(
        open_multi_device_personal_state(
            &vec_obj.agent_id,
            "folders",
            vec_obj.version,
            &vec_obj.device_a_id,
            &sk_a,
            &sealed_bytes,
        )
        .is_err()
    );
    assert!(
        open_multi_device_personal_state(
            &vec_obj.agent_id,
            &vec_obj.slot,
            vec_obj.version + 1,
            &vec_obj.device_a_id,
            &sk_a,
            &sealed_bytes,
        )
        .is_err()
    );
    Ok(())
}

#[test]
fn exact_128kib_boundary_seals_for_16_devices_and_one_byte_over_is_refused() -> TestResult {
    let agt = format_typed_id(IdKind::Agent, 77);
    let mut mixed_devices = Vec::with_capacity(16);
    let mut mlkem_devices = Vec::with_capacity(16);
    for i in 0..16u64 {
        let did = format_typed_id(IdKind::Device, i + 1);
        let mixed_suite = if i % 2 == 0 {
            CipherSuiteId::HpkeXwingChaCha20Poly1305
        } else {
            CipherSuiteId::HpkeMlKem1024P384Aes256Gcm
        };
        mixed_devices.push((
            did.clone(),
            DeviceKeyMaterial::generate(format!("mix-{i}"), mixed_suite)?,
        ));
        mlkem_devices.push((
            did,
            DeviceKeyMaterial::generate(
                format!("mlk-{i}"),
                CipherSuiteId::HpkeMlKem1024P384Aes256Gcm,
            )?,
        ));
    }

    // Build a valid document with 32 feeds and 100 sources (respecting every per-feed 512 B and
    // per-source 1,024 B bound), then size root `extra["pad"]` so compact JSON is EXACTLY
    // `MAX_FEEDS_DOC_PADDED_BYTES` (131,072 bytes = 128 KiB).
    let mut doc = NamedFeedsDocV1::default();
    let mut src_idx = 0usize;
    for fi in 0..MAX_FEEDS_PER_AGENT {
        let count = if fi < 3 {
            32
        } else if fi == 3 {
            MAX_TOTAL_FEED_SOURCES - 96
        } else {
            0
        };
        let mut sources = Vec::with_capacity(count);
        for _ in 0..count {
            src_idx += 1;
            let mut src = FeedSourceV1::new(
                format!("{src_idx:016x}"),
                FeedSourceKind::Board,
                format_typed_id(IdKind::Board, src_idx as u64),
                Some(format!("b/board-{src_idx}")),
            );
            src.extra
                .insert("note".into(), serde_json::json!("a".repeat(800)));
            sources.push(src);
        }
        let mut feed = NamedFeedV1::new(
            format!("{:016x}", 0xaa00 + fi),
            format!("feed-{fi}"),
            sources,
        );
        feed.extra
            .insert("meta".into(), serde_json::json!("m".repeat(380)));
        doc.feeds.push(feed);
    }
    doc.extra.insert("pad".into(), json!(""));
    let base_len = serde_json::to_vec(&doc)?.len();
    assert!(
        base_len < MAX_FEEDS_DOC_PADDED_BYTES,
        "base doc ({base_len} B) must leave room to hit exact 128 KiB boundary"
    );
    let pad_chars = MAX_FEEDS_DOC_PADDED_BYTES - base_len;
    doc.extra.insert("pad".into(), json!("x".repeat(pad_chars)));
    let exact_compact_len = serde_json::to_vec(&doc)?.len();
    assert_eq!(exact_compact_len, MAX_FEEDS_DOC_PADDED_BYTES);

    let padded = doc.encode_padded_bytes()?;
    assert_eq!(
        padded.len(),
        MAX_FEEDS_DOC_PADDED_BYTES,
        "exact 128 KiB compact document must pad to exactly 131,072 bytes"
    );

    // Seal the exact 128 KiB document to 16 mixed devices AND to 16 worst-case ML-KEM-1024-P384
    // devices; both MUST fit within the 256 KiB personal-state envelope cap and round-trip.
    for devices in [&mixed_devices, &mlkem_devices] {
        let refs: Vec<PersonalStateDeviceKey<'_>> = devices
            .iter()
            .map(|(did, km)| PersonalStateDeviceKey {
                device_id: did.as_str(),
                cipher_suite: km.hpke_suite,
                hpke_pubkey: &km.hpke_public_key,
            })
            .collect();
        let sealed =
            seal_multi_device_personal_state(&agt, "feeds", 1, &devices[0].0, &refs, &padded)?;
        assert!(
            sealed.ciphertext.len() <= MAX_PERSONAL_STATE_CIPHERTEXT_BYTES,
            "16-device sealed 128 KiB doc ({} B) exceeded 256 KiB cap",
            sealed.ciphertext.len()
        );
        let sk_first = HpkePrivateKey::new(devices[0].1.hpke_private_key.clone());
        let sk_last = HpkePrivateKey::new(devices[15].1.hpke_private_key.clone());
        let opened_first = open_multi_device_personal_state(
            &agt,
            "feeds",
            1,
            &devices[0].0,
            &sk_first,
            &sealed.ciphertext,
        )?;
        let opened_last = open_multi_device_personal_state(
            &agt,
            "feeds",
            1,
            &devices[15].0,
            &sk_last,
            &sealed.ciphertext,
        )?;
        assert_eq!(opened_first.len(), MAX_FEEDS_DOC_PADDED_BYTES);
        assert_eq!(opened_first, padded);
        assert_eq!(opened_last, padded);
    }

    // One single byte over 128 KiB (`131_073` compact -> `135_168` padded) MUST be refused with
    // `DocumentTooLarge` (`PAYLOAD_TOO_LARGE`).
    doc.extra
        .insert("pad".into(), json!("x".repeat(pad_chars + 1)));
    assert_eq!(
        serde_json::to_vec(&doc)?.len(),
        MAX_FEEDS_DOC_PADDED_BYTES + 1
    );
    let Err(err) = doc.encode_padded_bytes() else {
        return Err("128 KiB + 1 byte document must fail".into());
    };
    assert_eq!(
        err,
        NamedFeedsError::DocumentTooLarge {
            size: MAX_FEEDS_DOC_PADDED_BYTES + FEED_DOC_PAD_BLOCK_BYTES,
        }
    );
    assert_eq!(err.error_code(), ErrorCode::PayloadTooLarge);
    Ok(())
}
