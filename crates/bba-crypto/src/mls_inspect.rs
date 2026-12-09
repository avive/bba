//! Server-safe public RFC 9420 PQ-MLS Delivery Service inspection and cryptographic
//! verification helpers: KeyPackage batch validation with lifetime and device-binding checks,
//! `GroupInfo` + `RatchetTree` cryptographic verification via `PublicGroup::from_external`,
//! Commit message framing inspection, and full server-side External Commit transition verification.

use crate::{
    sha384, verify_bound_mls_credential, CryptoError, ExpectedMlsDeviceIdentity,
    MlsDeviceBindingCredential, BBA_PQ_MLS_CIPHERSUITE,
};
use openmls::messages::{group_info::GroupInfo, ConfirmationTag};
use openmls::prelude::tls_codec::{Deserialize as _, Serialize as _, Size as _};
use openmls::prelude::*;
use openmls_libcrux_crypto::Provider as LibcruxMlsProvider;
use std::collections::HashSet;

/// Public RFC 9420 `KeyPackage` framing metadata inspected by the Delivery Service without
/// accessing any private key material.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MlsKeyPackageMeta {
    /// Deterministic SHA-384 reference over the TLS-serialized `KeyPackage` for single-use dedup.
    pub key_package_ref_sha384: [u8; 48],
    pub cipher_suite_raw: u16,
    pub is_last_resort: bool,
    /// RFC 9420 `Lifetime.not_before` in Unix seconds.
    pub not_before_secs: u64,
    /// RFC 9420 `Lifetime.not_after` in Unix seconds.
    pub not_after_secs: u64,
}

/// Public RFC 9420 `GroupInfo` framing metadata inspected by the Delivery Service.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MlsGroupInfoMeta {
    pub group_id: Vec<u8>,
    pub epoch: u64,
    pub cipher_suite_raw: u16,
    pub has_inline_ratchet_tree: bool,
}

/// Parsed non-blank leaf identity and raw credential material extracted from a verified RFC 9420
/// `RatchetTree`, enabling the Delivery Service to verify EVERY leaf's BBA
/// [`MlsDeviceBindingCredential`] against registered device signing public keys.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MlsTreeLeafCredential {
    pub agent_id: u64,
    pub device_id: u64,
    pub credential_bytes: Vec<u8>,
    pub mls_signature_key: Vec<u8>,
}

/// Cryptographically verified RFC 9420 `GroupInfo` + `RatchetTree` bundle validated via
/// OpenMLS `PublicGroup::from_external` (verifying tree integrity, unique keys, `GroupInfo`
/// MLS signature, `tree_hash` binding, `external_pub` extension, unique BBA device leaves,
/// canonical `GroupContext`, and `ConfirmationTag`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MlsGroupInfoVerified {
    pub group_id: Vec<u8>,
    pub epoch: u64,
    pub cipher_suite_raw: u16,
    pub has_inline_ratchet_tree: bool,
    pub tree_hash: Vec<u8>,
    /// Complete TLS-serialized RFC 9420 `GroupContext` (version, ciphersuite, group_id, epoch,
    /// tree_hash, confirmed_transcript_hash, extensions).
    pub group_context_bytes: Vec<u8>,
    /// Deterministic SHA-384 digest over `group_context_bytes`.
    pub group_context_sha384: [u8; 48],
    /// Join-critical `external_pub` bytes from the `GroupInfo` extension.
    pub external_pub_bytes: Vec<u8>,
    /// TLS-serialized RFC 9420 `ConfirmationTag` from the verified `GroupInfo`.
    pub confirmation_tag_bytes: Vec<u8>,
    /// Domain-separated SHA-384 digest binding ALL join-critical `GroupInfo` fields
    /// (`GroupContext`, `external_pub`, and `ConfirmationTag`) for same-epoch fork detection and
    /// External Commit parent CAS.
    pub join_state_sha384: [u8; 48],
    /// Exact number of occupied non-blank leaves in the verified `RatchetTree`.
    pub leaf_count: usize,
    /// Unique `(agent_id, device_id)` identities extracted from every non-blank leaf's BBA
    /// `MlsDeviceBindingCredential` in the verified `RatchetTree`.
    pub member_devices: Vec<(u64, u64)>,
    /// Full leaf credential payloads for server-side verification against registered device keys.
    pub member_leaf_credentials: Vec<MlsTreeLeafCredential>,
    pub signer_credential_bytes: Vec<u8>,
    pub signer_signature_key: Vec<u8>,
}

/// Public RFC 9420 External Commit `PublicMessage` framing metadata inspected by the Delivery Service.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MlsExternalCommitMeta {
    pub group_id: Vec<u8>,
    pub epoch: u64,
}

/// Public RFC 9420 Commit message framing metadata (`PublicMessage` or `PrivateMessage`)
/// inspected by the Delivery Service without decrypting application payloads.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MlsCommitMessageMeta {
    pub group_id: Vec<u8>,
    pub epoch: u64,
    pub is_public: bool,
}

/// Result of full server-side cryptographic verification of an RFC 9420 External Commit against
/// the channel's current `GroupInfo` + `RatchetTree` and the joining HTTP caller's identity.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MlsExternalCommitVerified {
    pub group_id: Vec<u8>,
    pub epoch: u64,
    pub new_epoch: u64,
    pub new_tree_hash: Vec<u8>,
    /// SHA-384 digest of the verified parent `GroupContext`.
    pub parent_group_context_sha384: [u8; 48],
    /// SHA-384 digest of the verified successor `GroupContext`.
    pub new_group_context_sha384: [u8; 48],
    /// Full join-critical fingerprint (`GroupContext`, `external_pub`, `ConfirmationTag`) of the
    /// verified parent `GroupInfo` bound into the committing CAS tx.
    pub parent_join_state_sha384: [u8; 48],
    /// Full join-critical fingerprint (`GroupContext`, `external_pub`, `ConfirmationTag`) of the
    /// verified successor `GroupInfo`.
    pub new_join_state_sha384: [u8; 48],
    pub new_leaf_count: usize,
    /// Unique `(agent_id, device_id)` leaf identities in the verified successor `RatchetTree`.
    pub new_member_devices: Vec<(u64, u64)>,
    /// Full successor leaf credential payloads for server-side verification against registered keys.
    pub new_member_leaf_credentials: Vec<MlsTreeLeafCredential>,
    pub removed_self_leaf: bool,
}

fn inspect_mls_key_package_with_provider(
    provider: &LibcruxMlsProvider,
    raw: &[u8],
    expected_owner: Option<&ExpectedMlsDeviceIdentity>,
    now_secs: Option<u64>,
) -> Result<MlsKeyPackageMeta, CryptoError> {
    let msg_in = MlsMessageIn::tls_deserialize_exact(raw)
        .map_err(|e| CryptoError::Mls(format!("invalid TLS-serialized KeyPackage: {e:?}")))?;
    let kp_in = match msg_in.extract() {
        MlsMessageBodyIn::KeyPackage(kp) => kp,
        other => {
            return Err(CryptoError::Mls(format!(
                "expected MLS KeyPackage message, got {other:?}"
            )));
        }
    };
    let kp = match now_secs {
        Some(now) => {
            let kp = kp_in
                .validate_with_lifetime_policy(
                    provider.crypto(),
                    ProtocolVersion::Mls10,
                    LeafNodeLifetimePolicy::Skip,
                )
                .map_err(|e| {
                    CryptoError::Mls(format!("invalid KeyPackage signature or format: {e:?}"))
                })?;
            let lt = kp.life_time();
            if !lt.has_acceptable_range() {
                return Err(CryptoError::Mls(
                    "KeyPackage lifetime range exceeds RFC 9420 maximum".into(),
                ));
            }
            if now < lt.not_before() || now >= lt.not_after() {
                return Err(CryptoError::Mls(format!(
                    "KeyPackage lifetime [{}, {}) is not valid at {now}",
                    lt.not_before(),
                    lt.not_after()
                )));
            }
            kp
        }
        None => kp_in
            .validate(provider.crypto(), ProtocolVersion::Mls10)
            .map_err(|e| {
                CryptoError::Mls(format!("invalid KeyPackage signature or format: {e:?}"))
            })?,
    };
    let suite_raw: u16 = kp.ciphersuite().into();
    let expected_suite_raw: u16 = BBA_PQ_MLS_CIPHERSUITE.into();
    if suite_raw != expected_suite_raw {
        return Err(CryptoError::Mls(format!(
            "unsupported MLS KeyPackage ciphersuite 0x{suite_raw:04x}"
        )));
    }
    if let Some(owner) = expected_owner {
        let leaf = kp.leaf_node();
        verify_bound_mls_credential(
            leaf.credential().serialized_content(),
            owner.agent_id,
            owner.device_id,
            &owner.device_signing_pubkey,
            leaf.signature_key().as_slice(),
        )?;
    }
    let lt = kp.life_time();
    let key_package_ref_sha384 = sha384(raw);
    Ok(MlsKeyPackageMeta {
        key_package_ref_sha384,
        cipher_suite_raw: suite_raw,
        is_last_resort: kp.last_resort(),
        not_before_secs: lt.not_before(),
        not_after_secs: lt.not_after(),
    })
}

/// Inspect a TLS-serialized RFC 9420 `KeyPackage` (`MlsMessageIn::KeyPackage`), validating its
/// wire framing, CNSA 2.0 Level-5 ciphersuite, RFC 9420 `Lifetime`, and `LastResort` flag.
pub fn inspect_mls_key_package(raw: &[u8]) -> Result<MlsKeyPackageMeta, CryptoError> {
    let provider = LibcruxMlsProvider::new()
        .map_err(|e| CryptoError::Mls(format!("init crypto failed: {e:?}")))?;
    inspect_mls_key_package_with_provider(&provider, raw, None, None)
}

/// Batch-inspect TLS-serialized RFC 9420 `KeyPackage`s using a single `LibcruxMlsProvider`
/// instance, checking CNSA 2.0 Level-5 ciphersuite, `is_last_resort` parity, RFC 9420 `Lifetime`
/// validity at `now_secs`, and (when provided) cryptographic BBA device-credential binding.
pub fn inspect_mls_key_packages_batch(
    items: &[(&[u8], bool)],
    expected_owner: Option<&ExpectedMlsDeviceIdentity>,
    now_secs: u64,
) -> Result<Vec<MlsKeyPackageMeta>, CryptoError> {
    let provider = LibcruxMlsProvider::new()
        .map_err(|e| CryptoError::Mls(format!("init crypto failed: {e:?}")))?;
    let mut out = Vec::with_capacity(items.len());
    for (idx, (raw, expected_last_resort)) in items.iter().enumerate() {
        let meta =
            inspect_mls_key_package_with_provider(&provider, raw, expected_owner, Some(now_secs))
                .map_err(|e| CryptoError::Mls(format!("key_packages[{idx}]: {e}")))?;
        if meta.is_last_resort != *expected_last_resort {
            return Err(CryptoError::Mls(format!(
                "key_packages[{idx}] is_last_resort flag does not match RFC 9420 LastResort extension"
            )));
        }
        out.push(meta);
    }
    Ok(out)
}

/// Inspect a TLS-serialized RFC 9420 `GroupInfo` (`MlsMessageIn::GroupInfo`), extracting its
/// unencrypted `group_id`, `epoch`, `ciphersuite`, and whether an inline ratchet tree is present.
pub fn inspect_mls_group_info(raw: &[u8]) -> Result<MlsGroupInfoMeta, CryptoError> {
    let msg_in = MlsMessageIn::tls_deserialize_exact(raw)
        .map_err(|e| CryptoError::Mls(format!("invalid TLS-serialized GroupInfo: {e:?}")))?;
    let vgi = match msg_in.extract() {
        MlsMessageBodyIn::GroupInfo(gi) => gi,
        other => {
            return Err(CryptoError::Mls(format!(
                "expected MLS GroupInfo message, got {other:?}"
            )));
        }
    };
    let suite_raw: u16 = vgi.ciphersuite().into();
    let expected_suite_raw: u16 = BBA_PQ_MLS_CIPHERSUITE.into();
    if suite_raw != expected_suite_raw {
        return Err(CryptoError::Mls(format!(
            "unsupported MLS GroupInfo ciphersuite 0x{suite_raw:04x}"
        )));
    }
    Ok(MlsGroupInfoMeta {
        group_id: vgi.group_id().as_slice().to_vec(),
        epoch: vgi.epoch().as_u64(),
        cipher_suite_raw: suite_raw,
        has_inline_ratchet_tree: vgi.extensions().ratchet_tree().is_some(),
    })
}

/// Validate a TLS-serialized out-of-band RFC 9420 `RatchetTreeIn`.
pub fn inspect_ratchet_tree(raw: &[u8]) -> Result<RatchetTreeIn, CryptoError> {
    RatchetTreeIn::tls_deserialize_exact(raw)
        .map_err(|e| CryptoError::Mls(format!("invalid TLS-serialized RatchetTree: {e:?}")))
}

fn load_verified_public_group(
    provider: &LibcruxMlsProvider,
    gi_raw: &[u8],
    external_tree_raw: Option<&[u8]>,
) -> Result<(PublicGroup, GroupInfo, bool), CryptoError> {
    let msg_in = MlsMessageIn::tls_deserialize_exact(gi_raw)
        .map_err(|e| CryptoError::Mls(format!("invalid TLS-serialized GroupInfo: {e:?}")))?;
    let vgi = match msg_in.extract() {
        MlsMessageBodyIn::GroupInfo(gi) => gi,
        other => {
            return Err(CryptoError::Mls(format!(
                "expected MLS GroupInfo message, got {other:?}"
            )));
        }
    };
    let suite_raw: u16 = vgi.ciphersuite().into();
    let expected_suite_raw: u16 = BBA_PQ_MLS_CIPHERSUITE.into();
    if suite_raw != expected_suite_raw {
        return Err(CryptoError::Mls(format!(
            "unsupported MLS GroupInfo ciphersuite 0x{suite_raw:04x}"
        )));
    }
    let has_inline = vgi.extensions().ratchet_tree().is_some();
    let tree_in = match (has_inline, external_tree_raw) {
        (true, Some(_)) => {
            return Err(CryptoError::Mls(
                "GroupInfo carries an inline RatchetTree extension; omit redundant ratchet_tree_b64"
                    .into(),
            ));
        }
        (false, None) => {
            return Err(CryptoError::Mls(
                "GroupInfo must carry an inline RatchetTree extension or be paired with ratchet_tree_b64"
                    .into(),
            ));
        }
        (true, None) => vgi
            .extensions()
            .ratchet_tree()
            .ok_or_else(|| CryptoError::Mls("missing inline RatchetTree extension".into()))?
            .ratchet_tree()
            .clone(),
        (false, Some(raw_tree)) => inspect_ratchet_tree(raw_tree)?,
    };
    let (public_group, group_info) = PublicGroup::from_external(
        provider.crypto(),
        provider.storage(),
        tree_in,
        vgi,
        ProposalStore::default(),
    )
    .map_err(|e| {
        CryptoError::Mls(format!(
            "GroupInfo / RatchetTree cryptographic verification failed: {e:?}"
        ))
    })?;
    if group_info.extensions().external_pub().is_none() {
        return Err(CryptoError::Mls(
            "GroupInfo is missing required RFC 9420 external_pub extension".into(),
        ));
    }
    Ok((public_group, group_info, has_inline))
}

/// Compute the deterministic domain-separated SHA-384 digest binding ALL join-critical
/// `GroupInfo` fields (`GroupContext`, `external_pub`, and `ConfirmationTag`) so same-epoch
/// parameter substitution cannot evade fork detection or External Commit parent CAS while still
/// permitting valid re-signatures by another active member of the exact same epoch state.
#[must_use]
pub fn mls_group_info_state_sha384(
    group_context_bytes: &[u8],
    external_pub_bytes: &[u8],
    confirmation_tag_bytes: &[u8],
) -> [u8; 48] {
    const DOMAIN: &[u8] = b"bba-mls-group-info-state-v1\0";
    let mut buf = Vec::with_capacity(
        DOMAIN.len()
            + 12
            + group_context_bytes.len()
            + external_pub_bytes.len()
            + confirmation_tag_bytes.len(),
    );
    buf.extend_from_slice(DOMAIN);
    buf.extend_from_slice(&(group_context_bytes.len() as u32).to_be_bytes());
    buf.extend_from_slice(group_context_bytes);
    buf.extend_from_slice(&(external_pub_bytes.len() as u32).to_be_bytes());
    buf.extend_from_slice(external_pub_bytes);
    buf.extend_from_slice(&(confirmation_tag_bytes.len() as u32).to_be_bytes());
    buf.extend_from_slice(confirmation_tag_bytes);
    sha384(&buf)
}

/// Compute the deterministic SHA-384 digest of the TLS-serialized RFC 9420 `GroupContext`
/// embedded in a `GroupInfo` message (fast header-only check that never decodes an external
/// `RatchetTree`).
pub fn inspect_mls_group_info_context_sha384(gi_raw: &[u8]) -> Result<[u8; 48], CryptoError> {
    let msg_in = MlsMessageIn::tls_deserialize_exact(gi_raw)
        .map_err(|e| CryptoError::Mls(format!("invalid TLS-serialized GroupInfo: {e:?}")))?;
    let vgi = match msg_in.extract() {
        MlsMessageBodyIn::GroupInfo(gi) => gi,
        other => {
            return Err(CryptoError::Mls(format!(
                "expected MLS GroupInfo message, got {other:?}"
            )));
        }
    };
    let ctx_bytes = vgi
        .group_context()
        .tls_serialize_detached()
        .map_err(|e| CryptoError::Mls(format!("serialize GroupContext failed: {e:?}")))?;
    Ok(sha384(&ctx_bytes))
}

/// Compute the header-only join-critical `GroupInfo` fingerprint binding `GroupContext`,
/// `external_pub`, AND `ConfirmationTag` without decoding any out-of-band `RatchetTree`, for
/// transactional same-epoch fork detection and External Commit parent CAS.
pub fn inspect_mls_group_info_state_sha384(gi_raw: &[u8]) -> Result<[u8; 48], CryptoError> {
    let msg_in = MlsMessageIn::tls_deserialize_exact(gi_raw)
        .map_err(|e| CryptoError::Mls(format!("invalid TLS-serialized GroupInfo: {e:?}")))?;
    let vgi = match msg_in.extract() {
        MlsMessageBodyIn::GroupInfo(gi) => gi,
        other => {
            return Err(CryptoError::Mls(format!(
                "expected MLS GroupInfo message, got {other:?}"
            )));
        }
    };
    let ctx_bytes = vgi
        .group_context()
        .tls_serialize_detached()
        .map_err(|e| CryptoError::Mls(format!("serialize GroupContext failed: {e:?}")))?;
    let ext_pub = vgi
        .extensions()
        .external_pub()
        .ok_or_else(|| {
            CryptoError::Mls("GroupInfo is missing required external_pub extension".into())
        })?
        .external_pub()
        .as_slice();
    let vgi_bytes = vgi
        .tls_serialize_detached()
        .map_err(|e| CryptoError::Mls(format!("serialize VerifiableGroupInfo failed: {e:?}")))?;
    let ext_len = vgi.extensions().tls_serialized_len();
    let conf_offset = ctx_bytes
        .len()
        .checked_add(ext_len)
        .ok_or_else(|| CryptoError::Mls("GroupInfo header offset overflow".into()))?;
    let mut rest = vgi_bytes
        .get(conf_offset..)
        .ok_or_else(|| CryptoError::Mls("GroupInfo truncated before ConfirmationTag".into()))?;
    let conf_tag = ConfirmationTag::tls_deserialize(&mut rest)
        .map_err(|e| CryptoError::Mls(format!("deserialize ConfirmationTag failed: {e:?}")))?;
    let signer_bytes = vgi
        .signer()
        .tls_serialize_detached()
        .map_err(|e| CryptoError::Mls(format!("serialize GroupInfo signer failed: {e:?}")))?;
    if !rest.starts_with(&signer_bytes) {
        return Err(CryptoError::Mls(
            "GroupInfo wire layout mismatch after ConfirmationTag".into(),
        ));
    }
    let conf_tag_bytes = conf_tag
        .tls_serialize_detached()
        .map_err(|e| CryptoError::Mls(format!("serialize ConfirmationTag failed: {e:?}")))?;
    Ok(mls_group_info_state_sha384(
        &ctx_bytes,
        ext_pub,
        &conf_tag_bytes,
    ))
}

type CollectedMemberLeaves = (Vec<(u64, u64)>, Vec<MlsTreeLeafCredential>);

fn collect_unique_member_leaves(
    public_group: &PublicGroup,
) -> Result<CollectedMemberLeaves, CryptoError> {
    let mut seen = HashSet::new();
    let mut devices = Vec::new();
    let mut leaves = Vec::new();
    for member in public_group.members() {
        let cred_bytes = member.credential.serialized_content().to_vec();
        let parsed = MlsDeviceBindingCredential::from_bytes(&cred_bytes)?;
        let pair = (parsed.agent_id, parsed.device_id);
        if !seen.insert(pair) {
            return Err(CryptoError::Mls(format!(
                "RatchetTree contains duplicate BBA device leaf ({}, {})",
                parsed.agent_id, parsed.device_id
            )));
        }
        devices.push(pair);
        leaves.push(MlsTreeLeafCredential {
            agent_id: parsed.agent_id,
            device_id: parsed.device_id,
            credential_bytes: cred_bytes,
            mls_signature_key: member.signature_key.as_slice().to_vec(),
        });
    }
    Ok((devices, leaves))
}

/// Cryptographically verify EVERY leaf in `leaves` against certified BBA device signing public
/// keys supplied by `resolve_device_pk`, preventing an active member from publishing a valid MLS
/// tree carrying forged credentials for non-publisher leaves.
pub fn verify_mls_tree_leaves_credentials<F>(
    leaves: &[MlsTreeLeafCredential],
    resolve_device_pk: F,
) -> Result<(), CryptoError>
where
    F: Fn(u64, u64) -> Option<Vec<u8>>,
{
    for leaf in leaves {
        let dev_pk = resolve_device_pk(leaf.agent_id, leaf.device_id).ok_or_else(|| {
            CryptoError::Mls(format!(
                "MLS RatchetTree leaf ({}, {}) is not a registered BBA device",
                leaf.agent_id, leaf.device_id
            ))
        })?;
        verify_bound_mls_credential(
            &leaf.credential_bytes,
            leaf.agent_id,
            leaf.device_id,
            &dev_pk,
            &leaf.mls_signature_key,
        )?;
    }
    Ok(())
}

/// Cryptographically verify a TLS-serialized RFC 9420 `GroupInfo` paired with either an inline
/// `RatchetTree` extension or out-of-band `external_tree_raw` (never neither and never both).
/// Runs OpenMLS `PublicGroup::from_external` to verify tree validity, unique leaf keys,
/// `GroupInfo` MLS signature, `tree_hash == group_context.tree_hash()`, `external_pub`, and unique
/// BBA `(agent_id, device_id)` leaves. When `expected_signer` is provided, also cryptographically
/// verifies that `GroupInfo.signer` carries a valid BBA `MlsDeviceBindingCredential` signed by
/// `expected_signer`.
pub fn inspect_mls_group_info_with_tree(
    gi_raw: &[u8],
    external_tree_raw: Option<&[u8]>,
    expected_signer: Option<&ExpectedMlsDeviceIdentity>,
) -> Result<MlsGroupInfoVerified, CryptoError> {
    let provider = LibcruxMlsProvider::new()
        .map_err(|e| CryptoError::Mls(format!("init crypto failed: {e:?}")))?;
    let (public_group, group_info, has_inline) =
        load_verified_public_group(&provider, gi_raw, external_tree_raw)?;
    let signer_leaf = public_group
        .leaf(group_info.signer())
        .ok_or_else(|| CryptoError::Mls("GroupInfo signer leaf missing from RatchetTree".into()))?;
    let signer_credential_bytes = signer_leaf.credential().serialized_content().to_vec();
    let signer_signature_key = signer_leaf.signature_key().as_slice().to_vec();
    if let Some(exp) = expected_signer {
        verify_bound_mls_credential(
            &signer_credential_bytes,
            exp.agent_id,
            exp.device_id,
            &exp.device_signing_pubkey,
            &signer_signature_key,
        )?;
    }
    let (member_devices, member_leaf_credentials) = collect_unique_member_leaves(&public_group)?;
    let group_context_bytes = public_group
        .group_context()
        .tls_serialize_detached()
        .map_err(|e| CryptoError::Mls(format!("serialize GroupContext failed: {e:?}")))?;
    let group_context_sha384 = sha384(&group_context_bytes);
    let external_pub_bytes = group_info
        .extensions()
        .external_pub()
        .ok_or_else(|| {
            CryptoError::Mls("GroupInfo is missing required RFC 9420 external_pub extension".into())
        })?
        .external_pub()
        .as_slice()
        .to_vec();
    let confirmation_tag_bytes = public_group
        .confirmation_tag()
        .tls_serialize_detached()
        .map_err(|e| CryptoError::Mls(format!("serialize ConfirmationTag failed: {e:?}")))?;
    let join_state_sha384 = mls_group_info_state_sha384(
        &group_context_bytes,
        &external_pub_bytes,
        &confirmation_tag_bytes,
    );
    let suite_raw: u16 = public_group.ciphersuite().into();
    Ok(MlsGroupInfoVerified {
        group_id: public_group.group_id().as_slice().to_vec(),
        epoch: public_group.group_context().epoch().as_u64(),
        cipher_suite_raw: suite_raw,
        has_inline_ratchet_tree: has_inline,
        tree_hash: public_group.group_context().tree_hash().to_vec(),
        group_context_bytes,
        group_context_sha384,
        external_pub_bytes,
        confirmation_tag_bytes,
        join_state_sha384,
        leaf_count: member_devices.len(),
        member_devices,
        member_leaf_credentials,
        signer_credential_bytes,
        signer_signature_key,
    })
}

/// Inspect a TLS-serialized RFC 9420 Commit message (`PublicMessage` or `PrivateMessage` with
/// `ContentType::Commit`), extracting its `group_id` and `epoch`.
pub fn inspect_mls_commit_message(raw: &[u8]) -> Result<MlsCommitMessageMeta, CryptoError> {
    let msg_in = MlsMessageIn::tls_deserialize_exact(raw)
        .map_err(|e| CryptoError::Mls(format!("invalid TLS-serialized MLS Commit: {e:?}")))?;
    match msg_in.extract() {
        MlsMessageBodyIn::PublicMessage(pm) => {
            if pm.content_type() != ContentType::Commit {
                return Err(CryptoError::Mls(
                    "MLS PublicMessage must have content_type Commit".into(),
                ));
            }
            Ok(MlsCommitMessageMeta {
                group_id: pm.group_id().as_slice().to_vec(),
                epoch: pm.epoch().as_u64(),
                is_public: true,
            })
        }
        MlsMessageBodyIn::PrivateMessage(pm) => {
            if pm.content_type() != ContentType::Commit {
                return Err(CryptoError::Mls(
                    "MLS PrivateMessage must have content_type Commit".into(),
                ));
            }
            Ok(MlsCommitMessageMeta {
                group_id: pm.group_id().as_slice().to_vec(),
                epoch: pm.epoch().as_u64(),
                is_public: false,
            })
        }
        other => Err(CryptoError::Mls(format!(
            "expected MLS PublicMessage or PrivateMessage Commit, got {other:?}"
        ))),
    }
}

/// Inspect a TLS-serialized RFC 9420 External Commit (`MlsMessageIn::PublicMessage` with
/// `ContentType::Commit` and `Sender::NewMemberCommit`), extracting its `group_id` and `epoch`.
pub fn inspect_mls_external_commit(raw: &[u8]) -> Result<MlsExternalCommitMeta, CryptoError> {
    let msg_in = MlsMessageIn::tls_deserialize_exact(raw)
        .map_err(|e| CryptoError::Mls(format!("invalid TLS-serialized External Commit: {e:?}")))?;
    let pub_msg = match msg_in.extract() {
        MlsMessageBodyIn::PublicMessage(pm) => pm,
        other => {
            return Err(CryptoError::Mls(format!(
                "expected MLS PublicMessage for External Commit, got {other:?}"
            )));
        }
    };
    if pub_msg.content_type() != ContentType::Commit {
        return Err(CryptoError::Mls(
            "External Commit PublicMessage must have content_type Commit".into(),
        ));
    }
    if !matches!(pub_msg.sender(), Sender::NewMemberCommit) {
        return Err(CryptoError::Mls(
            "External Commit PublicMessage must have sender NewMemberCommit".into(),
        ));
    }
    Ok(MlsExternalCommitMeta {
        group_id: pub_msg.group_id().as_slice().to_vec(),
        epoch: pub_msg.epoch().as_u64(),
    })
}

/// Server-side cryptographic verification of an RFC 9420 External Commit against the channel's
/// current `GroupInfo` + `RatchetTree`, proving without accessing any group secrets that:
/// 1. `ext_commit_raw` is a valid RFC 9420 `NewMemberCommit` transitioning `current_public_group`;
/// 2. the joining `UpdatePath` leaf carries a valid BBA `MlsDeviceBindingCredential` bound to
///    `expected_caller` (`agent_id`, `device_id`, `device_signing_pubkey`);
/// 3. no `Add`, `Update`, `PSK`, or `ReInit` proposals are smuggled in, and any `Remove`
///    proposal removes strictly an existing leaf owned by `expected_caller` (self-resync); and
/// 4. `(new_gi_raw, new_tree_raw)` is a valid `GroupInfo` + `RatchetTree` at `epoch + 1` signed
///    by `expected_caller` whose `tree_hash` exactly matches the staged commit's new `GroupContext`.
pub fn inspect_and_verify_external_commit(
    current_gi_raw: &[u8],
    current_tree_raw: Option<&[u8]>,
    ext_commit_raw: &[u8],
    new_gi_raw: &[u8],
    new_tree_raw: Option<&[u8]>,
    expected_caller: &ExpectedMlsDeviceIdentity,
) -> Result<MlsExternalCommitVerified, CryptoError> {
    let provider = LibcruxMlsProvider::new()
        .map_err(|e| CryptoError::Mls(format!("init crypto failed: {e:?}")))?;
    let (current_pg, current_gi, _) =
        load_verified_public_group(&provider, current_gi_raw, current_tree_raw)?;
    let msg_in = MlsMessageIn::tls_deserialize_exact(ext_commit_raw)
        .map_err(|e| CryptoError::Mls(format!("invalid TLS-serialized External Commit: {e:?}")))?;
    let pub_msg = match msg_in.extract() {
        MlsMessageBodyIn::PublicMessage(pm) => pm,
        other => {
            return Err(CryptoError::Mls(format!(
                "expected MLS PublicMessage for External Commit, got {other:?}"
            )));
        }
    };
    if pub_msg.content_type() != ContentType::Commit {
        return Err(CryptoError::Mls(
            "External Commit PublicMessage must have content_type Commit".into(),
        ));
    }
    if !matches!(pub_msg.sender(), Sender::NewMemberCommit) {
        return Err(CryptoError::Mls(
            "External Commit PublicMessage must have sender NewMemberCommit".into(),
        ));
    }
    let commit_confirmation_tag_bytes = pub_msg
        .confirmation_tag()
        .ok_or_else(|| {
            CryptoError::Mls("External Commit PublicMessage is missing ConfirmationTag".into())
        })?
        .tls_serialize_detached()
        .map_err(|e| CryptoError::Mls(format!("serialize Commit ConfirmationTag failed: {e:?}")))?;
    let parent_ctx_bytes = current_pg
        .group_context()
        .tls_serialize_detached()
        .map_err(|e| CryptoError::Mls(format!("serialize parent GroupContext failed: {e:?}")))?;
    let parent_group_context_sha384 = sha384(&parent_ctx_bytes);
    let parent_ext_pub = current_gi
        .extensions()
        .external_pub()
        .ok_or_else(|| CryptoError::Mls("parent GroupInfo missing external_pub".into()))?
        .external_pub()
        .as_slice();
    let parent_conf_tag = current_pg
        .confirmation_tag()
        .tls_serialize_detached()
        .map_err(|e| CryptoError::Mls(format!("serialize parent ConfirmationTag failed: {e:?}")))?;
    let parent_join_state_sha384 =
        mls_group_info_state_sha384(&parent_ctx_bytes, parent_ext_pub, &parent_conf_tag);
    let processed = current_pg
        .process_message(provider.crypto(), pub_msg)
        .map_err(|e| CryptoError::Mls(format!("External Commit validation failed: {e:?}")))?;
    let staged = match processed.into_content() {
        ProcessedMessageContent::StagedCommitMessage(s) => s,
        other => {
            return Err(CryptoError::Mls(format!(
                "expected StagedCommitMessage for External Commit, got {other:?}"
            )));
        }
    };
    if staged.add_proposals().next().is_some()
        || staged.update_proposals().next().is_some()
        || staged.psk_proposals().next().is_some()
        || staged.reinit_proposal().is_some()
    {
        return Err(CryptoError::Mls(
            "External Commit may not contain Add, Update, PSK, or ReInit proposals".into(),
        ));
    }
    let mut removed_self_leaf = false;
    for rem in staged.remove_proposals() {
        let removed_leaf = current_pg
            .leaf(rem.remove_proposal().removed())
            .ok_or_else(|| {
                CryptoError::Mls("External Commit Remove proposal targets blank leaf".into())
            })?;
        let removed_cred =
            MlsDeviceBindingCredential::from_bytes(removed_leaf.credential().serialized_content())?;
        if removed_cred.agent_id != expected_caller.agent_id
            || removed_cred.device_id != expected_caller.device_id
        {
            return Err(CryptoError::Mls(
                "External Commit Remove proposal may only remove the caller's own prior device leaf"
                    .into(),
            ));
        }
        removed_self_leaf = true;
    }
    let join_leaf = staged.update_path_leaf_node().ok_or_else(|| {
        CryptoError::Mls("External Commit is missing required UpdatePath leaf node".into())
    })?;
    verify_bound_mls_credential(
        join_leaf.credential().serialized_content(),
        expected_caller.agent_id,
        expected_caller.device_id,
        &expected_caller.device_signing_pubkey,
        join_leaf.signature_key().as_slice(),
    )?;

    // Verify the paired post-commit GroupInfo + RatchetTree using a fresh provider so the
    // ephemeral storage of `current_pg` cannot collide with `new_gi`'s same `group_id`.
    let new_verified =
        inspect_mls_group_info_with_tree(new_gi_raw, new_tree_raw, Some(expected_caller))?;
    let current_gid = current_pg.group_id().as_slice();
    let current_epoch = current_pg.group_context().epoch().as_u64();
    let staged_ctx_bytes = staged
        .group_context()
        .tls_serialize_detached()
        .map_err(|e| CryptoError::Mls(format!("serialize staged GroupContext failed: {e:?}")))?;
    if new_verified.group_id != current_gid {
        return Err(CryptoError::Mls(
            "new_group_info group_id does not match current GroupInfo".into(),
        ));
    }
    if new_verified.epoch != current_epoch.saturating_add(1) {
        return Err(CryptoError::Mls(format!(
            "new_group_info epoch ({}) must equal current epoch + 1 ({})",
            new_verified.epoch,
            current_epoch.saturating_add(1)
        )));
    }
    // Compare COMPLETE canonical TLS-serialized GroupContext (version, ciphersuite, group_id,
    // epoch, tree_hash, confirmed_transcript_hash, extensions) AND exact ConfirmationTag!
    if new_verified.group_context_bytes != staged_ctx_bytes {
        return Err(CryptoError::Mls(
            "new_group_info canonical GroupContext does not match External Commit resulting GroupContext"
                .into(),
        ));
    }
    if new_verified.confirmation_tag_bytes != commit_confirmation_tag_bytes {
        return Err(CryptoError::Mls(
            "new_group_info ConfirmationTag does not match External Commit ConfirmationTag".into(),
        ));
    }
    Ok(MlsExternalCommitVerified {
        group_id: current_gid.to_vec(),
        epoch: current_epoch,
        new_epoch: new_verified.epoch,
        new_tree_hash: new_verified.tree_hash,
        parent_group_context_sha384,
        new_group_context_sha384: new_verified.group_context_sha384,
        parent_join_state_sha384,
        new_join_state_sha384: new_verified.join_state_sha384,
        new_leaf_count: new_verified.leaf_count,
        new_member_devices: new_verified.member_devices,
        new_member_leaf_credentials: new_verified.member_leaf_credentials,
        removed_self_leaf,
    })
}
