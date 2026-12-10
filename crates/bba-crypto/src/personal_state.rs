//! Multi-device PQ-HPKE + AES-256-GCM personal state envelope (`PUT/GET /v1/state/{slot}`).
//!
//! Uses exclusively audited `bba-crypto` primitives (RFC 9180 PQ-HPKE + AES-256-GCM):
//! - Every write generates a fresh ephemeral 32-byte `K_blob` (`Zeroizing<[u8; 32]>`) and 12-byte
//!   nonce via OS CSPRNG so revoking a device automatically excludes it on the next write with zero
//!   stale sync-key window.
//! - Payload AEAD binds `aad = "state:{agent_id}:{slot}:v{version}"`.
//! - Each active device's wrapped key binds `info = b"bba-personal-state-v1"` and
//!   `aad = "state:{agent_id}:{slot}:v{version}:dek:{device_id}"`.
//! - Opening fails closed with [`PersonalStateError::DeviceNotWrapped`] when the local device is
//!   absent from `wrapped_keys`, preventing a newly enrolled device from silently overwriting
//!   another device's synced state.

use crate::{
    CryptoError, HpkePrivateKey, HpkePublicKey, PqHpkeBox, aes256_gcm_open, aes256_gcm_seal,
    random_bytes,
};
use bba_proto::{CipherSuiteId, b64_decode, b64_encode};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use zeroize::Zeroizing;

/// RFC 9180 PQ-HPKE `info` string for synced personal client state blobs.
pub const PERSONAL_STATE_HPKE_INFO: &[u8] = b"bba-personal-state-v1";

/// Maximum decoded ciphertext size permitted by `PUT/GET /v1/state/{slot}` (256 KiB).
pub const MAX_PERSONAL_STATE_CIPHERTEXT_BYTES: usize = 256 * 1024;

/// Maximum active devices wrapped in a single multi-device personal state envelope.
pub const MAX_PERSONAL_STATE_DEVICES: usize = 16;

/// Typed errors for sealing and opening multi-device encrypted personal state blobs.
#[derive(Debug, thiserror::Error)]
pub enum PersonalStateError {
    #[error(
        "caller device `{device_id}` is missing from active device keys (revoked or not enrolled)"
    )]
    CallerDeviceMissing { device_id: String },
    #[error(
        "encrypted {slot} state does not include this device (`{device_id}`); run 'bba mute sync' from an earlier device or pass --no-filter"
    )]
    DeviceNotWrapped { slot: String, device_id: String },
    #[error("personal state ciphertext exceeds maximum size ({size} > {max} bytes)")]
    PayloadTooLarge { size: usize, max: usize },
    #[error("invalid personal state envelope: {0}")]
    InvalidEnvelope(String),
    #[error("crypto error: {0}")]
    Crypto(#[from] CryptoError),
}

/// Active device PQ-HPKE public key entry passed to [`seal_multi_device_personal_state`].
#[derive(Debug, Clone, Copy)]
pub struct PersonalStateDeviceKey<'a> {
    pub device_id: &'a str,
    pub cipher_suite: CipherSuiteId,
    pub hpke_pubkey: &'a [u8],
}

/// One device's PQ-HPKE-wrapped ephemeral 32-byte `K_blob` inside the v1 multi-device envelope.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PersonalStateWrappedKey {
    pub device_id: String,
    pub cipher_suite: CipherSuiteId,
    pub encapsulated_key_b64: String,
    pub wrapped_key_b64: String,
}

/// Self-contained v1 multi-device envelope serialized into `PutEncryptedPersonalStateDto.ciphertext_b64`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MultiDevicePersonalStateEnvelopeV1 {
    pub v: u8,
    pub nonce_b64: String,
    pub wrapped_keys: Vec<PersonalStateWrappedKey>,
    pub payload_ciphertext_b64: String,
}

/// Sealed multi-device personal state ready for `PUT /v1/state/{slot}` signing and upload.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SealedPersonalState {
    pub cipher_suite: CipherSuiteId,
    pub encapsulated_key: Vec<u8>,
    pub ciphertext: Vec<u8>,
}

/// Build the payload AES-256-GCM AAD (`"state:{agent_id}:{slot}:v{version}"`).
#[must_use]
pub fn personal_state_blob_aad(agent_id: &str, slot: &str, version: u64) -> String {
    format!("state:{agent_id}:{slot}:v{version}")
}

/// Build one device's PQ-HPKE DEK wrap AAD (`"state:{agent_id}:{slot}:v{version}:dek:{device_id}"`).
#[must_use]
pub fn personal_state_dek_aad(agent_id: &str, slot: &str, version: u64, device_id: &str) -> String {
    format!("state:{agent_id}:{slot}:v{version}:dek:{device_id}")
}

/// Seal `plaintext` for `1..=16` active devices under a fresh ephemeral 32-byte `K_blob`
/// (AES-256-GCM + per-device RFC 9180 PQ-HPKE wrap).
///
/// Fails closed if `self_device_id` is absent from `active_devices`, if `active_devices` is
/// empty or exceeds 16 devices, if duplicate `device_id`s appear, or if the serialized envelope
/// exceeds `256 KiB`.
pub fn seal_multi_device_personal_state(
    agent_id: &str,
    slot: &str,
    next_version: u64,
    self_device_id: &str,
    active_devices: &[PersonalStateDeviceKey<'_>],
    plaintext: &[u8],
) -> Result<SealedPersonalState, PersonalStateError> {
    if active_devices.is_empty() || active_devices.len() > MAX_PERSONAL_STATE_DEVICES {
        return Err(PersonalStateError::InvalidEnvelope(format!(
            "active_devices count must be 1..={MAX_PERSONAL_STATE_DEVICES}, got {}",
            active_devices.len()
        )));
    }
    let mut seen = HashSet::with_capacity(active_devices.len());
    for d in active_devices {
        if !seen.insert(d.device_id) {
            return Err(PersonalStateError::InvalidEnvelope(format!(
                "duplicate device_id `{}` in active_devices",
                d.device_id
            )));
        }
    }
    if !seen.contains(self_device_id) {
        return Err(PersonalStateError::CallerDeviceMissing {
            device_id: self_device_id.to_string(),
        });
    }

    let k_blob = Zeroizing::new(random_bytes::<32>()?);
    let blob_aad = personal_state_blob_aad(agent_id, slot, next_version);
    let (nonce, payload_ct) = aes256_gcm_seal(&k_blob, blob_aad.as_bytes(), plaintext)?;

    let mut wrapped_keys = Vec::with_capacity(active_devices.len());
    let mut outer_suite_enc: Option<(CipherSuiteId, Vec<u8>)> = None;
    for d in active_devices {
        let dek_aad = personal_state_dek_aad(agent_id, slot, next_version, d.device_id);
        let mut hpke = PqHpkeBox::for_suite(d.cipher_suite)?;
        let recipient_pk = HpkePublicKey::new(d.hpke_pubkey.to_vec());
        let (enc, wrapped_ct) = hpke.seal_oneshot(
            &recipient_pk,
            PERSONAL_STATE_HPKE_INFO,
            dek_aad.as_bytes(),
            k_blob.as_slice(),
        )?;
        if d.device_id == self_device_id {
            outer_suite_enc = Some((d.cipher_suite, enc.clone()));
        }
        wrapped_keys.push(PersonalStateWrappedKey {
            device_id: d.device_id.to_string(),
            cipher_suite: d.cipher_suite,
            encapsulated_key_b64: b64_encode(&enc),
            wrapped_key_b64: b64_encode(&wrapped_ct),
        });
    }

    let (outer_suite, outer_enc) =
        outer_suite_enc.ok_or_else(|| PersonalStateError::CallerDeviceMissing {
            device_id: self_device_id.to_string(),
        })?;
    let envelope = MultiDevicePersonalStateEnvelopeV1 {
        v: 1,
        nonce_b64: b64_encode(&nonce),
        wrapped_keys,
        payload_ciphertext_b64: b64_encode(&payload_ct),
    };
    let ciphertext = serde_json::to_vec(&envelope)
        .map_err(|e| PersonalStateError::InvalidEnvelope(format!("serialize envelope: {e}")))?;
    if ciphertext.len() > MAX_PERSONAL_STATE_CIPHERTEXT_BYTES {
        return Err(PersonalStateError::PayloadTooLarge {
            size: ciphertext.len(),
            max: MAX_PERSONAL_STATE_CIPHERTEXT_BYTES,
        });
    }
    Ok(SealedPersonalState {
        cipher_suite: outer_suite,
        encapsulated_key: outer_enc,
        ciphertext,
    })
}

/// Open a personal state blob fetched from `GET /v1/state/{slot}`.
///
/// - When `ciphertext` is a `v == 1` multi-device JSON envelope, unwraps `K_blob` strictly for
///   `self_device_id` (returning [`PersonalStateError::DeviceNotWrapped`] if absent) and decrypts
///   `payload_ciphertext_b64` under `aad = "state:{agent_id}:{slot}:v{version}"`.
/// - Falls back to direct single-device PQ-HPKE decryption (`state:{agent_id}:{slot}:v{version}`
///   then legacy `state:{agent_id}:{slot}`) only when `ciphertext` is NOT a multi-device JSON
///   envelope.
#[allow(
    clippy::too_many_arguments,
    reason = "personal state open requires identity, slot, CAS version, local HPKE key, and outer PQ-HPKE fields"
)]
pub fn open_multi_device_personal_state(
    agent_id: &str,
    slot: &str,
    version: u64,
    self_device_id: &str,
    self_hpke_priv: &HpkePrivateKey,
    outer_suite: CipherSuiteId,
    outer_enc: &[u8],
    ciphertext: &[u8],
) -> Result<Vec<u8>, PersonalStateError> {
    if ciphertext.len() > MAX_PERSONAL_STATE_CIPHERTEXT_BYTES {
        return Err(PersonalStateError::PayloadTooLarge {
            size: ciphertext.len(),
            max: MAX_PERSONAL_STATE_CIPHERTEXT_BYTES,
        });
    }

    if ciphertext.first() == Some(&b'{')
        && let Ok(val) = serde_json::from_slice::<serde_json::Value>(ciphertext)
        && let Some(obj) = val.as_object()
        && obj.contains_key("v")
    {
        let version_tag = obj
            .get("v")
            .and_then(serde_json::Value::as_u64)
            .ok_or_else(|| {
                PersonalStateError::InvalidEnvelope(
                    "multi-device envelope `v` must be integer".into(),
                )
            })?;
        if version_tag != 1 {
            return Err(PersonalStateError::InvalidEnvelope(format!(
                "unsupported multi-device personal state envelope version `{version_tag}`"
            )));
        }
        let env: MultiDevicePersonalStateEnvelopeV1 = serde_json::from_value(val)
            .map_err(|e| PersonalStateError::InvalidEnvelope(e.to_string()))?;
        let Some(entry) = env
            .wrapped_keys
            .iter()
            .find(|k| k.device_id == self_device_id)
        else {
            return Err(PersonalStateError::DeviceNotWrapped {
                slot: slot.to_string(),
                device_id: self_device_id.to_string(),
            });
        };
        let enc = b64_decode(&entry.encapsulated_key_b64).map_err(|e| {
            PersonalStateError::InvalidEnvelope(format!("invalid wrapped enc b64: {e}"))
        })?;
        let wrapped = b64_decode(&entry.wrapped_key_b64).map_err(|e| {
            PersonalStateError::InvalidEnvelope(format!("invalid wrapped key b64: {e}"))
        })?;
        let dek_aad = personal_state_dek_aad(agent_id, slot, version, self_device_id);
        let hpke = PqHpkeBox::for_suite(entry.cipher_suite)?;
        let k_blob_vec = Zeroizing::new(hpke.open_oneshot(
            &enc,
            self_hpke_priv,
            PERSONAL_STATE_HPKE_INFO,
            dek_aad.as_bytes(),
            &wrapped,
        )?);
        let k_blob_arr: Zeroizing<[u8; 32]> =
            Zeroizing::new(k_blob_vec.as_slice().try_into().map_err(|_| {
                PersonalStateError::InvalidEnvelope("unwrapped DEK must be 32 bytes".into())
            })?);
        let nonce_vec = b64_decode(&env.nonce_b64)
            .map_err(|e| PersonalStateError::InvalidEnvelope(format!("invalid nonce_b64: {e}")))?;
        let nonce_arr: [u8; 12] = nonce_vec
            .as_slice()
            .try_into()
            .map_err(|_| PersonalStateError::InvalidEnvelope("nonce must be 12 bytes".into()))?;
        let payload_ct = b64_decode(&env.payload_ciphertext_b64).map_err(|e| {
            PersonalStateError::InvalidEnvelope(format!("invalid payload_ciphertext_b64: {e}"))
        })?;
        let blob_aad = personal_state_blob_aad(agent_id, slot, version);
        let plain = aes256_gcm_open(&k_blob_arr, &nonce_arr, blob_aad.as_bytes(), &payload_ct)?;
        return Ok(plain);
    }

    // Backward-compatible single-device direct PQ-HPKE fallback.
    let hpke = PqHpkeBox::for_suite(outer_suite)?;
    let versioned_aad = personal_state_blob_aad(agent_id, slot, version);
    if let Ok(plain) = hpke.open_oneshot(
        outer_enc,
        self_hpke_priv,
        PERSONAL_STATE_HPKE_INFO,
        versioned_aad.as_bytes(),
        ciphertext,
    ) {
        return Ok(plain);
    }
    let legacy_aad = format!("state:{agent_id}:{slot}");
    let plain = hpke.open_oneshot(
        outer_enc,
        self_hpke_priv,
        PERSONAL_STATE_HPKE_INFO,
        legacy_aad.as_bytes(),
        ciphertext,
    )?;
    Ok(plain)
}
