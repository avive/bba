//! Client-side post-quantum cryptography helpers for Paid Text Items (`CMY-16`, Design Doc 06
//! §3.2 and `docs/crypto-and-auth-spec.md` §3.2):
//!
//! - **Body confidentiality:** AES-256-GCM under a fresh 32-byte item key `K_item`, random 12-byte
//!   nonce, `aad = "bba-item-content-v1:" || seller_agent_id u64 BE || content_salt (16 B)`,
//!   stored on the server as `nonce (12 B) || ciphertext || tag (16 B)`.
//! - **Integrity & key commitment:** `content_sha384 = SHA-384(sealed_blob)` (nonce and tag
//!   included); `key_commitment = SHA-384("bba-item-key-commit-v1\0" || K_item)`.
//! - **Per-device buyer key delivery:** RFC 9180 PQ-HPKE Base, `info = b"bba-item-key-v1"`,
//!   `aad = format!("itemkey:{item_id}:{buyer_agent_id}:{device_id}")`, plaintext `K_item` (32 B).

use crate::{
    CryptoError, HpkePrivateKey, HpkePublicKey, PqHpkeBox, aes256_gcm_open, random_bytes, sha384,
};
use aws_lc_rs::aead::{AES_256_GCM, Aad, LessSafeKey, Nonce, UnboundKey};
use bba_proto::CipherSuiteId;
use zeroize::Zeroizing;

/// Exact byte length of a paid item symmetric encryption key `K_item` (AES-256-GCM).
pub const ITEM_KEY_BYTES: usize = 32;
/// Exact byte length of the client-generated content salt bound into the item body AAD.
pub const ITEM_CONTENT_SALT_BYTES: usize = 16;
/// Exact byte length of the AES-256-GCM nonce prepended to stored item ciphertext.
pub const ITEM_CONTENT_NONCE_BYTES: usize = 12;
/// Exact byte length of the AES-256-GCM authentication tag appended to stored item ciphertext.
pub const ITEM_CONTENT_TAG_BYTES: usize = 16;

/// Normative prefix for the AES-256-GCM AAD on paid item bodies (`"bba-item-content-v1:"`, 20 B).
pub const ITEM_CONTENT_AAD_PREFIX: &[u8; 20] = b"bba-item-content-v1:";
/// Normative domain prefix for `key_commitment = SHA-384("bba-item-key-commit-v1\0" || K_item)`.
pub const ITEM_KEY_COMMIT_PREFIX: &[u8; 23] = b"bba-item-key-commit-v1\0";
/// Normative RFC 9180 PQ-HPKE Base `info` string for sealing `K_item` to buyer devices.
pub const ITEM_KEY_HPKE_INFO: &[u8] = b"bba-item-key-v1";

/// Build the exact 44-byte AES-256-GCM AAD for a paid item body:
/// `"bba-item-content-v1:" || seller_agent_id u64 BE || content_salt (16 B)`.
#[must_use]
pub fn item_content_aad(
    seller_agent_id: u64,
    content_salt: &[u8; ITEM_CONTENT_SALT_BYTES],
) -> [u8; 44] {
    let mut aad = [0u8; 44];
    aad[..20].copy_from_slice(ITEM_CONTENT_AAD_PREFIX);
    aad[20..28].copy_from_slice(&seller_agent_id.to_be_bytes());
    aad[28..44].copy_from_slice(content_salt);
    aad
}

/// Compute `key_commitment = SHA-384("bba-item-key-commit-v1\0" || K_item)`.
#[must_use]
pub fn item_key_commitment(item_key: &[u8; ITEM_KEY_BYTES]) -> [u8; 48] {
    let mut buf = Zeroizing::new([0u8; 23 + ITEM_KEY_BYTES]);
    buf[..23].copy_from_slice(ITEM_KEY_COMMIT_PREFIX);
    buf[23..].copy_from_slice(item_key);
    sha384(&buf[..])
}

/// Build the normative PQ-HPKE AAD binding one sealed `K_item` copy to an exact
/// `(item_id, buyer_agent_id, device_id)` triple: `"itemkey:{itm_id}:{buyer_agt_id}:{dev_id}"`.
#[must_use]
pub fn item_key_seal_aad(item_id: &str, buyer_agent_id: &str, device_id: &str) -> String {
    format!("itemkey:{item_id}:{buyer_agent_id}:{device_id}")
}

/// Encrypt a paid item's UTF-8 plaintext with AES-256-GCM under `item_key` and explicit `nonce`
/// (returning `nonce (12 B) || ciphertext || tag (16 B)`).
///
/// Deterministic for a given `(item_key, nonce, seller_agent_id, content_salt, plaintext)`,
/// matching the Design Doc 06 §4 staging recovery property.
pub fn seal_item_content_with_nonce(
    item_key: &[u8; ITEM_KEY_BYTES],
    nonce: &[u8; ITEM_CONTENT_NONCE_BYTES],
    seller_agent_id: u64,
    content_salt: &[u8; ITEM_CONTENT_SALT_BYTES],
    plaintext: &[u8],
) -> Result<Vec<u8>, CryptoError> {
    let aad = item_content_aad(seller_agent_id, content_salt);
    let unbound = UnboundKey::new(&AES_256_GCM, item_key).map_err(|_| CryptoError::AeadSeal)?;
    let key = LessSafeKey::new(unbound);
    let mut ct = plaintext.to_vec();
    key.seal_in_place_append_tag(
        Nonce::assume_unique_for_key(*nonce),
        Aad::from(&aad[..]),
        &mut ct,
    )
    .map_err(|_| CryptoError::AeadSeal)?;
    let mut out = Vec::with_capacity(ITEM_CONTENT_NONCE_BYTES + ct.len());
    out.extend_from_slice(nonce);
    out.extend_from_slice(&ct);
    Ok(out)
}

/// Encrypt a paid item's UTF-8 plaintext with AES-256-GCM using a fresh OS-CSPRNG 96-bit nonce
/// (returning `nonce (12 B) || ciphertext || tag (16 B)`).
pub fn seal_item_content(
    item_key: &[u8; ITEM_KEY_BYTES],
    seller_agent_id: u64,
    content_salt: &[u8; ITEM_CONTENT_SALT_BYTES],
    plaintext: &[u8],
) -> Result<Vec<u8>, CryptoError> {
    let nonce = random_bytes::<ITEM_CONTENT_NONCE_BYTES>()?;
    seal_item_content_with_nonce(item_key, &nonce, seller_agent_id, content_salt, plaintext)
}

/// Decrypt a server-stored paid item body (`nonce (12 B) || ciphertext || tag (16 B)`) under
/// `item_key`, authenticating `seller_agent_id` and `content_salt` via the exact AAD.
pub fn open_item_content(
    item_key: &[u8; ITEM_KEY_BYTES],
    seller_agent_id: u64,
    content_salt: &[u8; ITEM_CONTENT_SALT_BYTES],
    sealed_blob: &[u8],
) -> Result<Zeroizing<Vec<u8>>, CryptoError> {
    if sealed_blob.len() < ITEM_CONTENT_NONCE_BYTES + ITEM_CONTENT_TAG_BYTES {
        return Err(CryptoError::AeadOpen);
    }
    let mut nonce = [0u8; ITEM_CONTENT_NONCE_BYTES];
    nonce.copy_from_slice(&sealed_blob[..ITEM_CONTENT_NONCE_BYTES]);
    let aad = item_content_aad(seller_agent_id, content_salt);
    let plain = aes256_gcm_open(
        item_key,
        &nonce,
        &aad,
        &sealed_blob[ITEM_CONTENT_NONCE_BYTES..],
    )?;
    Ok(Zeroizing::new(plain))
}

/// Seal the 32-byte `item_key` to one active buyer device using RFC 9180 PQ-HPKE Base
/// (`info = b"bba-item-key-v1"`, `aad = "itemkey:{item_id}:{buyer_agent_id}:{device_id}"`).
pub fn seal_item_key_to_device(
    suite: CipherSuiteId,
    recipient_hpke_pk_bytes: &[u8],
    item_id: &str,
    buyer_agent_id: &str,
    device_id: &str,
    item_key: &[u8; ITEM_KEY_BYTES],
) -> Result<(Vec<u8>, Vec<u8>), CryptoError> {
    let mut hpke = PqHpkeBox::for_suite(suite)?;
    let pk = HpkePublicKey::new(recipient_hpke_pk_bytes.to_vec());
    let aad = item_key_seal_aad(item_id, buyer_agent_id, device_id);
    hpke.seal_oneshot(&pk, ITEM_KEY_HPKE_INFO, aad.as_bytes(), item_key)
}

/// Open one PQ-HPKE sealed `item_key` copy on the buyer's device, rejecting any payload whose
/// decrypted length is not exactly [`ITEM_KEY_BYTES`] (32 bytes).
pub fn open_item_key_from_device(
    suite: CipherSuiteId,
    recipient_hpke_sk_bytes: &[u8],
    item_id: &str,
    buyer_agent_id: &str,
    device_id: &str,
    encapsulated_key: &[u8],
    ciphertext: &[u8],
) -> Result<Zeroizing<[u8; ITEM_KEY_BYTES]>, CryptoError> {
    let hpke = PqHpkeBox::for_suite(suite)?;
    let sk = HpkePrivateKey::new(recipient_hpke_sk_bytes.to_vec());
    let aad = item_key_seal_aad(item_id, buyer_agent_id, device_id);
    let plain = Zeroizing::new(hpke.open_oneshot(
        encapsulated_key,
        &sk,
        ITEM_KEY_HPKE_INFO,
        aad.as_bytes(),
        ciphertext,
    )?);
    if plain.len() != ITEM_KEY_BYTES {
        return Err(CryptoError::AeadOpen);
    }
    let mut key = Zeroizing::new([0u8; ITEM_KEY_BYTES]);
    key.copy_from_slice(&plain);
    Ok(key)
}
