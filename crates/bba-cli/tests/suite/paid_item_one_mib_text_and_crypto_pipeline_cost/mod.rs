//! Measures what a 1 MiB paid text item costs on its way through the real `hgy` text checks and
//! crypto primitives, against a 64 KiB baseline.
//!
//! It prototypes a design that is not built: paid content items in
//! `docs/design/06-selling-and-lifecycle.md` (records in §1.2, limits in §2, the create, deliver
//! and received flows of §3.2, the CLI of §4, and the "1 MiB item end to end" test of §7). No item
//! code exists, so this module copies the one piece of client logic the design reuses, the chunked
//! pure-text check of `validate_and_screen_state_text` (`src/cmd_state.rs`, copied in
//! `fixture.rs`), and otherwise calls the real `bba_safety`, `bba_crypto` and `bba_proto`
//! functions in the order the design names them (`stages.rs`, `size_independent.rs`).
//!
//! It asserts only correctness: the body and the item key round trip, a token that straddles a
//! chunk edge is still caught, and every encoded request fits the server body class the design
//! mounts it under (a class overflow fails loudly with the numbers). Everything else is printed:
//! time and size per stage. Timings depend on the machine and the build profile; they are
//! indicative only.
//!
//! Not measured, because no primitive exists yet: the item routes and records on the server, the
//! staging record's format (only the existing passphrase-blob seal it would use is timed), and the
//! crate-private hook runner (a stand-in process, `/usr/bin/wc -c`, measures the cost of piping
//! the hook payload instead).
//!
//! Ignored by default. Run it on its own, in release for timing, from the root repository:
//!
//! ```text
//! nice -n 10 cargo nextest run --manifest-path open/Cargo.toml -p hgy --release \
//!     --run-ignored only -E 'test(/measure_paid_item_one_mib_pipeline/)' --no-capture
//! ```
#![cfg(unix)]

use bba_crypto::{
    HpkePrivateKey, HpkePublicKey, PersonalStateDeviceKey, PersonalStateError, PqHpkeBox,
    RootIdentity, aes256_gcm_open, aes256_gcm_seal, aes256_gcm_seal_with_nonce, random_bytes,
    seal_multi_device_personal_state, seal_passphrase_blob, sha384, verify_ml_dsa_87,
};
use bba_proto::{
    CipherSuiteId, DeviceInboxSealDto, IdKind, b64_decode, b64_encode, format_typed_id,
    parse_typed_id,
};
use bba_safety::{NonceFence, sanitize_pure_text, scan_local_prompt_injection, scan_outbound_dlp};
use serde_json::{Map, Value, json};
use std::collections::BTreeSet;
use std::io::Write as _;
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

mod fixture;
mod report;
mod size_independent;
mod stages;

use fixture::*;
use report::*;
use size_independent::*;
use stages::*;

const KIB: usize = 1024;
const MIB: usize = 1024 * KIB;

/// Chunk size and overlap of the existing chunked pure-text check in `src/cmd_state.rs`, which
/// the design reuses for items because `sanitize_pure_text` refuses more than 64 KiB.
const PURE_TEXT_CHUNK_BYTES: usize = 60 * KIB;
const PURE_TEXT_OVERLAP_BYTES: usize = 256;

/// The design's body limit: 1 MiB of plaintext. The stored blob is the 12-byte nonce, the
/// ciphertext and the 16-byte tag, so at most 1,048,604 bytes, which the design says encodes to
/// 1,398,140 base64 characters.
const MAX_ITEM_PLAINTEXT_BYTES: usize = MIB;
const MAX_ITEM_CONTENT_LEN: usize = MIB + 12 + 16;
const DESIGN_BASE64_CHARS_OF_MAX_BODY: usize = 1_398_140;

/// The server's `BodyClass::LargeE2ee` limit (`LARGE_E2EE_BODY_LIMIT`,
/// `crates/bba-server/src/lib.rs`), under which the design mounts `POST /v1/items` and
/// `POST /v1/items/{id}/deliveries`. Copied: the server crate is outside this workspace.
const LARGE_E2EE_BODY_LIMIT: usize = 4 * MIB;

/// Delivery limits: up to 32 buyers per call, one seal per active device of a buyer (at most 16),
/// at most 512 seals per call.
const MAX_BUYERS_PER_DELIVERY: usize = 32;
const MAX_SEALS_PER_BUYER: usize = 16;
const MAX_SEALS_PER_DELIVERY: usize = 512;

/// The design's crypto labels for item bodies and item keys.
const ITEM_CONTENT_AAD_LABEL: &[u8] = b"bba-item-content-v1:";
const ITEM_KEY_COMMIT_LABEL: &[u8] = b"bba-item-key-commit-v1\0";
const ITEM_KEY_HPKE_INFO: &[u8] = b"bba-item-key-v1";

/// The card's text at its largest: title and description may be up to four times their 128 B
/// and 2,048 B limits before NFKC, with at most 8 tags of at most 32 bytes.
const WORST_TITLE_RAW_BYTES: usize = 4 * 128;
const WORST_DESCRIPTION_RAW_BYTES: usize = 4 * 2048;
const WORST_TAG_COUNT: usize = 8;
const WORST_TAG_BYTES: usize = 32;

/// The `item_keys` slot holds at most the seller's held items (200 for a Reputable seller) plus
/// those still owing a delivery; the seller's own list reads at most 250 items.
const ITEM_KEYS_REQUIRED_ENTRIES: usize = 250;
/// The design's estimate of the slot's capacity, reported against the measured one.
const DESIGN_ITEM_KEYS_ESTIMATE: usize = 1_500;

const SELLER_AGENT_ID: u64 = 0x0001_8f3a_2b4c_0001;
const ITEM_RAW_ID: u64 = 0x0001_8f3a_2b4c_7777;
const FIRST_BUYER_AGENT_ID: u64 = 0x0001_8f3a_2c00_0001;
const FIRST_XWING_DEVICE_ID: u64 = 0x0001_8f3a_2d00_0001;
const FIRST_MLKEM_DEVICE_ID: u64 = 0x0001_8f3a_2e00_0001;

const RUNS: usize = 5;
const HEAVY_RUNS: usize = 3;

#[test]
#[ignore = "measurement of an unbuilt design; run explicitly with --run-ignored only"]
fn measure_paid_item_one_mib_pipeline() {
    if let Err(failure) = run_measurement() {
        panic!("paid item measurement failed: {failure}");
    }
}

fn run_measurement() -> Result<(), String> {
    print_environment();

    let out_dir = TempDir::create()?;
    let ctx = Fixed {
        seller: RootIdentity::generate().map_err(|e| format!("seller identity: {e:?}"))?,
        xwing: make_devices(
            CipherSuiteId::HpkeXwingChaCha20Poly1305,
            MAX_SEALS_PER_BUYER,
            FIRST_XWING_DEVICE_ID,
        )?,
        mlkem: make_devices(
            CipherSuiteId::HpkeMlKem1024P384Aes256Gcm,
            MAX_SEALS_PER_BUYER,
            FIRST_MLKEM_DEVICE_ID,
        )?,
        out_dir: out_dir.0.clone(),
        // There is no `IdKind::Item` yet; an `itm_` ID has the length of any other typed ID.
        item_id: format_typed_id(IdKind::Market, ITEM_RAW_ID).replacen("mkt_", "itm_", 1),
        seller_agent_id: format_typed_id(IdKind::Agent, SELLER_AGENT_ID),
    };

    let large_body = build_one_mib_body()?;
    let small_body = fit_to_length(large_body.clone(), 64 * KIB);
    ensure(
        large_body.len() == MAX_ITEM_PLAINTEXT_BYTES && small_body.len() == 64 * KIB,
        format!(
            "fixture sizes: {} and {} bytes",
            large_body.len(),
            small_body.len()
        ),
    )?;

    let small = measure_body("64 KiB", &small_body, &ctx)?;
    let large = measure_body("1 MiB", &large_body, &ctx)?;
    let once = measure_size_independent(&ctx)?;

    print_summary(&small, &large, &once);
    Ok(())
}

// ---------------------------------------------------------------------------------------------
// Buyer devices and the fixed context every stage reads.
// ---------------------------------------------------------------------------------------------

struct BuyerDevice {
    device_id: u64,
    suite: CipherSuiteId,
    sk: HpkePrivateKey,
    pk: HpkePublicKey,
}

struct Fixed {
    seller: RootIdentity,
    xwing: Vec<BuyerDevice>,
    mlkem: Vec<BuyerDevice>,
    out_dir: PathBuf,
    item_id: String,
    seller_agent_id: String,
}

fn make_devices(
    suite: CipherSuiteId,
    count: usize,
    first_id: u64,
) -> Result<Vec<BuyerDevice>, String> {
    (0..count as u64)
        .map(|i| {
            let mut hpke = PqHpkeBox::for_suite(suite).map_err(|e| format!("hpke suite: {e:?}"))?;
            let (sk, pk) = hpke
                .generate_keypair()
                .map_err(|e| format!("hpke keypair: {e:?}"))?;
            Ok(BuyerDevice {
                device_id: first_id + i,
                suite,
                sk,
                pk,
            })
        })
        .collect()
}
