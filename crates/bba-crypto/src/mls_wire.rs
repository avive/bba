//! TLS-serialized RFC 9420 PQ-MLS Delivery Service wire helpers on [`MlsAgentClient`] for
//! KeyPackages (single-use & last-resort), staged `Add` + `Welcome` commits (without pre-CAS
//! merge), out-of-band `RatchetTree` + committer-signed `GroupInfo` export, isolated offline-admin
//! `ExternalCommit` staging & promotion, epoch-authenticated application messages, and BBA
//! device-bound credential & ACL transition verification across every leaf.

use crate::{
    inspect_ratchet_tree, sha384, verify_bound_mls_credential, CryptoError, MlsAgentClient,
    MlsDeviceBindingCredential, WelcomeReceipt, BBA_PQ_MLS_CIPHERSUITE, MAX_WELCOME_RECEIPTS,
};
use openmls::prelude::tls_codec::{Deserialize as _, SecretVLBytes, Serialize as _};
use openmls::prelude::*;
use openmls_libcrux_crypto::Provider as LibcruxMlsProvider;
use openmls_traits::storage::{StorageProvider as _, CURRENT_VERSION as MLS_STORAGE_VERSION};
use openmls_traits::types::HpkeCiphertext;
use std::cmp::Ordering;
use std::collections::{HashSet, VecDeque};
use zeroize::Zeroizing;

fn push_tls_varint_vec(out: &mut Vec<u8>, data: &[u8]) -> Result<(), CryptoError> {
    let len = data.len();
    if len < 64 {
        out.push(len as u8);
    } else if len < 16_384 {
        out.extend_from_slice(&((len as u16) | 0x4000).to_be_bytes());
    } else if let Ok(len_u32) = u32::try_from(len)
        && len_u32 < (1u32 << 30)
    {
        out.extend_from_slice(&(len_u32 | 0x8000_0000).to_be_bytes());
    } else {
        return Err(CryptoError::Mls("TLS vector length exceeds 30-bit varint".into()));
    }
    out.extend_from_slice(data);
    Ok(())
}

fn encode_mls_kdf_label(
    label: &str,
    context: &[u8],
    length: usize,
) -> Result<Vec<u8>, CryptoError> {
    let len_u16 = u16::try_from(length)
        .map_err(|_| CryptoError::Mls("MLS KDF output length exceeds u16".into()))?;
    let full_label = format!("MLS 1.0 {label}");
    let mut out = Vec::with_capacity(2 + 4 + full_label.len() + 4 + context.len());
    out.extend_from_slice(&len_u16.to_be_bytes());
    push_tls_varint_vec(&mut out, full_label.as_bytes())?;
    push_tls_varint_vec(&mut out, context)?;
    Ok(out)
}

/// Decrypt `Welcome.encrypted_group_info` using `matched_bundle.init_private_key()` and validate
/// its decrypted `GroupInfo` body (including any embedded inline `0x0002` `ratchet_tree`
/// extension) with our zero-allocation structural bounds validator BEFORE handing the `Welcome`
/// to `StagedWelcome::new_from_welcome`, preventing an adversarial committer from sneaking a
/// blank-node OOM bomb inside an encrypted Welcome payload.
fn verify_welcome_decrypted_group_info_bounds(
    crypto: &impl openmls_traits::crypto::OpenMlsCrypto,
    suite: Ciphersuite,
    init_private_key: &[u8],
    kem_output: &[u8],
    ciphertext: &[u8],
    encrypted_group_info: &[u8],
) -> Result<(), CryptoError> {
    let mut encrypt_ctx = Vec::with_capacity(32 + encrypted_group_info.len());
    push_tls_varint_vec(&mut encrypt_ctx, b"MLS 1.0 Welcome")?;
    push_tls_varint_vec(&mut encrypt_ctx, encrypted_group_info)?;
    let hpke_ct = HpkeCiphertext {
        kem_output: kem_output.into(),
        ciphertext: ciphertext.into(),
    };
    let gs_plain = Zeroizing::new(
        crypto
            .hpke_open(
                suite.hpke_config(),
                &hpke_ct,
                init_private_key,
                &encrypt_ctx,
                &[],
            )
            .map_err(|e| CryptoError::Mls(format!("decrypt Welcome GroupSecrets failed: {e:?}")))?,
    );
    let joiner_secret = Zeroizing::new(crate::mls_inspect::extract_welcome_joiner_secret(&gs_plain)?);
    let hash_len = suite.hash_length();
    let zero_psk = vec![0u8; hash_len];
    let intermediate = crypto
        .hkdf_extract(suite.hash_algorithm(), &joiner_secret, &zero_psk)
        .map_err(|e| CryptoError::Mls(format!("Welcome HKDF-Extract failed: {e:?}")))?;
    let welcome_label = encode_mls_kdf_label("welcome", &[], hash_len)?;
    let welcome_secret = crypto
        .hkdf_expand(
            suite.hash_algorithm(),
            intermediate.as_slice(),
            &welcome_label,
            hash_len,
        )
        .map_err(|e| CryptoError::Mls(format!("Welcome secret derive failed: {e:?}")))?;
    let key_label = encode_mls_kdf_label("key", &[], suite.aead_key_length())?;
    let welcome_key = crypto
        .hkdf_expand(
            suite.hash_algorithm(),
            welcome_secret.as_slice(),
            &key_label,
            suite.aead_key_length(),
        )
        .map_err(|e| CryptoError::Mls(format!("Welcome AEAD key derive failed: {e:?}")))?;
    let nonce_label = encode_mls_kdf_label("nonce", &[], suite.aead_nonce_length())?;
    let welcome_nonce = crypto
        .hkdf_expand(
            suite.hash_algorithm(),
            welcome_secret.as_slice(),
            &nonce_label,
            suite.aead_nonce_length(),
        )
        .map_err(|e| CryptoError::Mls(format!("Welcome AEAD nonce derive failed: {e:?}")))?;
    let gi_plain = Zeroizing::new(
        crypto
            .aead_decrypt(
                suite.aead_algorithm(),
                welcome_key.as_slice(),
                encrypted_group_info,
                welcome_nonce.as_slice(),
                &[],
            )
            .map_err(|e| {
                CryptoError::Mls(format!("decrypt Welcome encrypted_group_info failed: {e:?}"))
            })?,
    );
    crate::mls_inspect::validate_group_info_body_wire_bounds(&gi_plain)
}

/// Read-only serde mirror of OpenMLS's persisted `MessageSecretsStore` used strictly to decrypt
/// incoming `PrivateMessage(Commit)` payloads and validate their RFC 9420 structural bounds BEFORE
/// handing them to `MlsGroup::process_message` (which would otherwise run unbounded `CommitIn`
/// deserialization on attacker-controlled decrypted payloads).
#[derive(serde::Serialize, serde::Deserialize)]
struct StoredMlsSecret {
    value: SecretVLBytes,
}

#[derive(serde::Serialize, serde::Deserialize)]
struct StoredSenderDataSecret {
    secret: StoredMlsSecret,
}

#[derive(serde::Serialize, serde::Deserialize)]
struct StoredSecretTreeNode {
    secret: StoredMlsSecret,
}

#[derive(serde::Serialize, serde::Deserialize)]
struct StoredAeadKey {
    value: SecretVLBytes,
}

#[derive(serde::Serialize, serde::Deserialize)]
struct StoredRatchetSecret {
    secret: StoredMlsSecret,
    generation: u32,
}

#[derive(serde::Serialize, serde::Deserialize)]
struct StoredDecryptionRatchet {
    past_secrets: VecDeque<Option<(StoredAeadKey, [u8; 12])>>,
    ratchet_head: StoredRatchetSecret,
}

#[derive(serde::Serialize, serde::Deserialize)]
enum StoredSenderRatchet {
    EncryptionRatchet(StoredRatchetSecret),
    DecryptionRatchet(StoredDecryptionRatchet),
    DualUse { ratchet_head: StoredRatchetSecret },
}

#[derive(serde::Serialize, serde::Deserialize)]
struct StoredSecretTree {
    own_index: u32,
    leaf_nodes: Vec<Option<StoredSecretTreeNode>>,
    parent_nodes: Vec<Option<StoredSecretTreeNode>>,
    handshake_sender_ratchets: Vec<Option<StoredSenderRatchet>>,
    size: u32,
}

#[derive(serde::Serialize, serde::Deserialize)]
struct StoredMessageSecrets {
    sender_data_secret: StoredSenderDataSecret,
    secret_tree: StoredSecretTree,
}

#[derive(serde::Serialize, serde::Deserialize)]
struct StoredMessageSecretsStore {
    message_secrets: StoredMessageSecrets,
}

impl openmls_traits::storage::Entity<MLS_STORAGE_VERSION> for StoredMessageSecretsStore {}
impl openmls_traits::storage::traits::MessageSecrets<MLS_STORAGE_VERSION>
    for StoredMessageSecretsStore
{
}

/// Maximum forward generation jump permitted by OpenMLS's default `SenderRatchetConfiguration`
/// (`maximum_forward_distance = 1000`), bounding pre-validation ratchet CPU work.
const MAX_RATCHET_FORWARD_DISTANCE: u32 = 1_000;

fn kdf_expand_mls_label(
    crypto: &impl openmls_traits::crypto::OpenMlsCrypto,
    suite: Ciphersuite,
    secret: &[u8],
    label: &str,
    context: &[u8],
    length: usize,
) -> Result<Zeroizing<Vec<u8>>, CryptoError> {
    let info = encode_mls_kdf_label(label, context, length)?;
    let out = crypto
        .hkdf_expand(suite.hash_algorithm(), secret, &info, length)
        .map_err(|e| CryptoError::Mls(format!("MLS KDF expand({label}) failed: {e:?}")))?;
    Ok(Zeroizing::new(out.as_slice().to_vec()))
}

fn derive_secret_tree_leaf_handshake_secret(
    crypto: &impl openmls_traits::crypto::OpenMlsCrypto,
    suite: Ciphersuite,
    tree: &mut StoredSecretTree,
    leaf_index: u32,
) -> Result<Zeroizing<Vec<u8>>, CryptoError> {
    let leaf_count = (tree.size / 2).saturating_add(1);
    if leaf_index >= leaf_count || (leaf_index as usize) >= tree.leaf_nodes.len() {
        return Err(CryptoError::Mls(
            "PrivateMessage sender leaf_index out of SecretTree bounds".into(),
        ));
    }
    if tree.leaf_nodes[leaf_index as usize].is_none() {
        let root_tree_idx = tree.size / 2;
        let mut cur = leaf_index
            .checked_mul(2)
            .ok_or_else(|| CryptoError::Mls("SecretTree leaf index overflow".into()))?;
        let mut empty_parents = Vec::new();
        while cur != root_tree_idx {
            let k = cur.trailing_ones();
            let b = (cur >> (k + 1)) & 1;
            let parent_tree_idx = (cur | (1u32 << k)) ^ (b << (k + 1));
            if parent_tree_idx.is_multiple_of(2) {
                return Err(CryptoError::Mls("invalid SecretTree parent node index".into()));
            }
            let p_idx = ((parent_tree_idx - 1) / 2) as usize;
            if p_idx >= tree.parent_nodes.len() {
                return Err(CryptoError::Mls(
                    "SecretTree parent index out of bounds".into(),
                ));
            }
            empty_parents.push(parent_tree_idx);
            if tree.parent_nodes[p_idx].is_some() {
                break;
            }
            cur = parent_tree_idx;
        }
        let hash_len = suite.hash_length();
        for p_tree_idx in empty_parents.into_iter().rev() {
            let p_idx = ((p_tree_idx - 1) / 2) as usize;
            let parent_secret = Zeroizing::new(
                tree.parent_nodes[p_idx]
                    .as_ref()
                    .ok_or_else(|| CryptoError::Mls("missing ancestor node in SecretTree".into()))?
                    .secret
                    .value
                    .as_slice()
                    .to_vec(),
            );
            let k = p_tree_idx.trailing_ones();
            if k == 0 {
                return Err(CryptoError::Mls("invalid SecretTree parent level 0".into()));
            }
            let left_tree_idx = p_tree_idx ^ (1u32 << (k - 1));
            let right_tree_idx = p_tree_idx ^ (3u32 << (k - 1));
            let left_secret =
                kdf_expand_mls_label(crypto, suite, &parent_secret, "tree", b"left", hash_len)?;
            let right_secret =
                kdf_expand_mls_label(crypto, suite, &parent_secret, "tree", b"right", hash_len)?;
            for (child_idx, child_sec) in [
                (left_tree_idx, left_secret),
                (right_tree_idx, right_secret),
            ] {
                if child_idx.is_multiple_of(2) {
                    let li = (child_idx / 2) as usize;
                    if li >= tree.leaf_nodes.len() {
                        return Err(CryptoError::Mls(
                            "SecretTree derived leaf out of bounds".into(),
                        ));
                    }
                    tree.leaf_nodes[li] = Some(StoredSecretTreeNode {
                        secret: StoredMlsSecret {
                            value: SecretVLBytes::new(child_sec.to_vec()),
                        },
                    });
                } else {
                    let pi = ((child_idx - 1) / 2) as usize;
                    if pi >= tree.parent_nodes.len() {
                        return Err(CryptoError::Mls(
                            "SecretTree derived parent out of bounds".into(),
                        ));
                    }
                    tree.parent_nodes[pi] = Some(StoredSecretTreeNode {
                        secret: StoredMlsSecret {
                            value: SecretVLBytes::new(child_sec.to_vec()),
                        },
                    });
                }
            }
        }
    }
    let leaf_secret = tree.leaf_nodes[leaf_index as usize]
        .as_ref()
        .ok_or_else(|| CryptoError::Mls("missing SecretTree leaf secret".into()))?
        .secret
        .value
        .as_slice();
    kdf_expand_mls_label(
        crypto,
        suite,
        leaf_secret,
        "handshake",
        b"",
        suite.hash_length(),
    )
}

fn derive_handshake_key_nonce_readonly(
    crypto: &impl openmls_traits::crypto::OpenMlsCrypto,
    suite: Ciphersuite,
    tree: &mut StoredSecretTree,
    leaf_index: u32,
    generation: u32,
) -> Result<(Zeroizing<Vec<u8>>, [u8; 12]), CryptoError> {
    if leaf_index == tree.own_index {
        return Err(CryptoError::Mls(
            "cannot process own PrivateMessage Commit via decryption ratchet".into(),
        ));
    }
    let li = leaf_index as usize;
    if li >= tree.handshake_sender_ratchets.len() {
        return Err(CryptoError::Mls(
            "PrivateMessage sender leaf_index out of handshake ratchet bounds".into(),
        ));
    }
    let dec = match tree.handshake_sender_ratchets[li].take() {
        Some(StoredSenderRatchet::DecryptionRatchet(dec)) => dec,
        Some(StoredSenderRatchet::EncryptionRatchet(_) | StoredSenderRatchet::DualUse { .. }) => {
            return Err(CryptoError::Mls(
                "cannot process own PrivateMessage Commit via encryption ratchet".into(),
            ));
        }
        None => {
            let hs_secret = derive_secret_tree_leaf_handshake_secret(crypto, suite, tree, leaf_index)?;
            StoredDecryptionRatchet {
                past_secrets: VecDeque::new(),
                ratchet_head: StoredRatchetSecret {
                    secret: StoredMlsSecret {
                        value: SecretVLBytes::new(hs_secret.to_vec()),
                    },
                    generation: 0,
                },
            }
        }
    };
    let head_gen = dec.ratchet_head.generation;
    if generation < head_gen {
        let offset = head_gen
            .checked_sub(generation)
            .and_then(|d| d.checked_sub(1))
            .ok_or_else(|| CryptoError::Mls("handshake ratchet generation underflow".into()))?
            as usize;
        let (key, nonce) = dec
            .past_secrets
            .get(offset)
            .and_then(|slot| slot.as_ref())
            .ok_or_else(|| {
                CryptoError::Mls("handshake ratchet past generation unavailable or reused".into())
            })?;
        return Ok((Zeroizing::new(key.value.as_slice().to_vec()), *nonce));
    }
    let steps = generation - head_gen;
    if steps > MAX_RATCHET_FORWARD_DISTANCE {
        return Err(CryptoError::Mls(
            "PrivateMessage Commit generation exceeds maximum forward ratchet distance".into(),
        ));
    }
    let hash_len = suite.hash_length();
    let key_len = suite.aead_key_length();
    let nonce_len = suite.aead_nonce_length();
    let mut cur_secret = Zeroizing::new(dec.ratchet_head.secret.value.as_slice().to_vec());
    let mut cur_gen = head_gen;
    for _ in 0..steps {
        cur_secret = kdf_expand_mls_label(
            crypto,
            suite,
            &cur_secret,
            "secret",
            &cur_gen.to_be_bytes(),
            hash_len,
        )?;
        cur_gen = cur_gen
            .checked_add(1)
            .ok_or_else(|| CryptoError::Mls("handshake ratchet generation overflow".into()))?;
    }
    let gen_be = cur_gen.to_be_bytes();
    let key = kdf_expand_mls_label(crypto, suite, &cur_secret, "key", &gen_be, key_len)?;
    let nonce_vec = kdf_expand_mls_label(crypto, suite, &cur_secret, "nonce", &gen_be, nonce_len)?;
    let nonce: [u8; 12] = nonce_vec
        .as_slice()
        .try_into()
        .map_err(|_| CryptoError::Mls("unexpected MLS AEAD nonce length".into()))?;
    Ok((key, nonce))
}

/// Decrypt an incoming RFC 9420 `PrivateMessage(Commit)` read-only using the group's persisted
/// `MessageSecretsStore` and run our zero-allocation structural bounds validator over the
/// decrypted `PrivateMessageContent` BEFORE `MlsGroup::process_message` deserializes `CommitIn`,
/// preventing a malicious group member from smuggling unbounded proposals, `UpdatePath` nodes,
/// X.509 credentials, or `0x0002` `ratchet_tree` extensions inside an encrypted Commit.
fn verify_private_commit_plaintext_bounds(
    group: &MlsGroup,
    prov: &LibcruxMlsProvider,
    commit_bytes: &[u8],
) -> Result<(), CryptoError> {
    if commit_bytes.len() < 4 || commit_bytes[0..4] != [0x00, 0x01, 0x00, 0x02] {
        return Ok(());
    }
    let parsed = crate::mls_inspect::validate_private_message_envelope(commit_bytes, 3)?;
    if parsed.group_id != group.group_id().as_slice() {
        return Err(CryptoError::Mls(
            "PrivateMessage Commit group_id does not match target group".into(),
        ));
    }
    if parsed.epoch != group.epoch().as_u64() {
        return Err(CryptoError::Mls(format!(
            "PrivateMessage Commit epoch {} does not match group epoch {}",
            parsed.epoch,
            group.epoch().as_u64()
        )));
    }
    let mut secrets_store = prov
        .storage()
        .message_secrets::<GroupId, StoredMessageSecretsStore>(group.group_id())
        .map_err(|e| CryptoError::Mls(format!("read group message secrets failed: {e:?}")))?
        .ok_or_else(|| CryptoError::Mls("missing persisted group message secrets".into()))?;
    let suite = group.ciphersuite();
    let crypto = prov.crypto();
    let sample_len = parsed.ciphertext.len().min(suite.hash_length());
    let sample = &parsed.ciphertext[..sample_len];
    let sd_secret = secrets_store
        .message_secrets
        .sender_data_secret
        .secret
        .value
        .as_slice();
    let sd_key = kdf_expand_mls_label(
        crypto,
        suite,
        sd_secret,
        "key",
        sample,
        suite.aead_key_length(),
    )?;
    let sd_nonce = kdf_expand_mls_label(
        crypto,
        suite,
        sd_secret,
        "nonce",
        sample,
        suite.aead_nonce_length(),
    )?;
    let mut sd_aad = Vec::with_capacity(16 + parsed.group_id.len());
    push_tls_varint_vec(&mut sd_aad, parsed.group_id)?;
    sd_aad.extend_from_slice(&parsed.epoch.to_be_bytes());
    sd_aad.push(parsed.content_type);
    let sd_plain = Zeroizing::new(
        crypto
            .aead_decrypt(
                suite.aead_algorithm(),
                &sd_key,
                parsed.encrypted_sender_data,
                &sd_nonce,
                &sd_aad,
            )
            .map_err(|e| {
                CryptoError::Mls(format!("decrypt PrivateMessage sender_data failed: {e:?}"))
            })?,
    );
    if sd_plain.len() != 12 {
        return Err(CryptoError::Mls(
            "malformed decrypted PrivateMessage MlsSenderData length".into(),
        ));
    }
    let leaf_index = u32::from_be_bytes([sd_plain[0], sd_plain[1], sd_plain[2], sd_plain[3]]);
    let generation = u32::from_be_bytes([sd_plain[4], sd_plain[5], sd_plain[6], sd_plain[7]]);
    let reuse_guard = [sd_plain[8], sd_plain[9], sd_plain[10], sd_plain[11]];

    let (msg_key, mut msg_nonce) = derive_handshake_key_nonce_readonly(
        crypto,
        suite,
        &mut secrets_store.message_secrets.secret_tree,
        leaf_index,
        generation,
    )?;
    for i in 0..4 {
        msg_nonce[i] ^= reuse_guard[i];
    }
    let mut content_aad =
        Vec::with_capacity(24 + parsed.group_id.len() + parsed.authenticated_data.len());
    push_tls_varint_vec(&mut content_aad, parsed.group_id)?;
    content_aad.extend_from_slice(&parsed.epoch.to_be_bytes());
    content_aad.push(parsed.content_type);
    push_tls_varint_vec(&mut content_aad, parsed.authenticated_data)?;
    let content_plain = Zeroizing::new(
        crypto
            .aead_decrypt(
                suite.aead_algorithm(),
                &msg_key,
                parsed.ciphertext,
                &msg_nonce,
                &content_aad,
            )
            .map_err(|e| {
                CryptoError::Mls(format!("decrypt PrivateMessage Commit payload failed: {e:?}"))
            })?,
    );
    crate::mls_inspect::validate_private_commit_content_wire_bounds(&content_plain)
}

/// Expected certified BBA device identity for verifying an MLS leaf's `MlsDeviceBindingCredential`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExpectedMlsDeviceIdentity {
    pub agent_id: u64,
    pub device_id: u64,
    pub device_signing_pubkey: Vec<u8>,
}

/// Expected BBA ACL transition accompanying an MLS commit fetched from
/// `GET /v1/channels/{id}/mls/commits`, enforced against the staged RFC 9420 commit before
/// calling `merge_staged_commit`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExpectedMlsCommitTransition {
    pub committer_agent_id: u64,
    pub committer_device_id: u64,
    pub allowed_add_agents: Vec<u64>,
    pub allowed_remove_agents: Vec<u64>,
    pub allowed_remove_device: Option<(u64, u64)>,
}

/// Staged TLS-serialized wire outputs produced when adding members to a PQ-MLS group BEFORE
/// merging `pending_commit` locally. Call [`MlsAgentClient::merge_pending_commit`] only after the
/// server CAS commit succeeds, or [`MlsAgentClient::clear_pending_commit`] on `409 CONFLICT` so
/// the caller can merge the winning commit cleanly from the parent epoch.
#[derive(Debug, Clone)]
pub struct StagedMlsAddCommit {
    pub commit_bytes: Vec<u8>,
    pub welcome_bytes: Vec<u8>,
    pub group_info_bytes: Vec<u8>,
    pub ratchet_tree_bytes: Vec<u8>,
}

/// Staged TLS-serialized wire outputs produced when removing device leaves (or committing an
/// update) on a DS-bootstrapped PQ-MLS group BEFORE merging `pending_commit` locally, including
/// the successor `GroupInfo` + out-of-band `RatchetTree` required by `POST /v1/channels/{id}/mls/commit`.
#[derive(Debug, Clone)]
pub struct StagedMlsRemoveCommit {
    pub commit_bytes: Vec<u8>,
    pub group_info_bytes: Vec<u8>,
    pub ratchet_tree_bytes: Vec<u8>,
}

/// Isolated RFC 9420 External Commit staged inside an ephemeral `LibcruxMlsProvider` so that
/// credential-verification errors or server `403`/`409` rejections never pollute
/// [`MlsAgentClient::provider`]. Call [`MlsAgentClient::promote_staged_external_commit`] ONLY
/// after the server CAS External Commit succeeds (`200 OK`).
pub struct StagedExternalCommit {
    pub commit_bytes: Vec<u8>,
    pub group_info_bytes: Vec<u8>,
    pub ratchet_tree_bytes: Vec<u8>,
    group: MlsGroup,
    staging_provider: LibcruxMlsProvider,
}

/// Outcome of processing an RFC 9420 `Welcome` message on [`MlsAgentClient`].
///
/// Returning [`Self::AlreadyJoined`] on idempotent redeliveries prevents a caller from acquiring a
/// second mutable `MlsGroup` handle pointing at the same per-group storage and message ratchet.
#[allow(
    clippy::large_enum_variant,
    reason = "Joined transfers direct ownership of the single authoritative MlsGroup handle"
)]
pub enum WelcomeJoinOutcome {
    /// First-time join (or explicitly authorized newer-epoch rejoin) transferring the single
    /// authoritative owned [`MlsGroup`] handle for this group.
    Joined(MlsGroup),
    /// Idempotent redelivery of an already-adopted Welcome (for either a consumed single-use
    /// KeyPackage or a reusable last-resort KeyPackage). Live group storage and ratchet state are
    /// untouched and no duplicate mutable handle is returned.
    AlreadyJoined {
        group_id: Vec<u8>,
        welcome_epoch: u64,
        current_epoch: u64,
    },
}

impl WelcomeJoinOutcome {
    /// Extract the owned [`MlsGroup`] when this Welcome produced a fresh join/rejoin, failing if
    /// the Welcome was an idempotent redelivery for an already-joined group.
    pub fn into_group(self) -> Result<MlsGroup, CryptoError> {
        match self {
            Self::Joined(group) => Ok(group),
            Self::AlreadyJoined {
                welcome_epoch,
                current_epoch,
                ..
            } => Err(CryptoError::Mls(format!(
                "Welcome at epoch {welcome_epoch} was already joined (live epoch {current_epoch})"
            ))),
        }
    }
}

/// Outputs produced by joining an existing PQ-MLS group via an offline-admin RFC 9420 External
/// Commit, using out-of-band `RatchetTree` transfer alongside `GroupInfo`.
pub struct ExternalCommitWire {
    pub group: MlsGroup,
    pub commit_bytes: Vec<u8>,
    pub group_info_bytes: Vec<u8>,
    pub ratchet_tree_bytes: Vec<u8>,
}

fn verify_credential_with_resolver<F>(
    cred_bytes: &[u8],
    leaf_mls_pk: &[u8],
    resolve_device_pk: &F,
) -> Result<MlsDeviceBindingCredential, CryptoError>
where
    F: Fn(u64, u64) -> Option<Vec<u8>>,
{
    let parsed = MlsDeviceBindingCredential::from_bytes(cred_bytes)?;
    let expected_pk = resolve_device_pk(parsed.agent_id, parsed.device_id).ok_or_else(|| {
        CryptoError::Mls(format!(
            "unrecognized BBA device ({}, {}) in MLS leaf credential",
            parsed.agent_id, parsed.device_id
        ))
    })?;
    verify_bound_mls_credential(
        cred_bytes,
        parsed.agent_id,
        parsed.device_id,
        &expected_pk,
        leaf_mls_pk,
    )
}

fn verify_member_leaf_with_resolver<F>(
    credential: &Credential,
    signature_key: &[u8],
    resolve_device_pk: &F,
) -> Result<MlsDeviceBindingCredential, CryptoError>
where
    F: Fn(u64, u64) -> Option<Vec<u8>>,
{
    verify_credential_with_resolver(
        credential.serialized_content(),
        signature_key,
        resolve_device_pk,
    )
}

impl MlsAgentClient {
    /// Generate a fresh CNSA 2.0 Level 5 RFC 9420 `KeyPackage` and TLS-serialize it as an
    /// `MlsMessageOut` suitable for `POST /v1/mls/key-packages`.
    pub fn create_key_package_bytes(&self, last_resort: bool) -> Result<Vec<u8>, CryptoError> {
        let signer = self.sig_keys.signer(self.provider.crypto());
        let mut builder = KeyPackage::builder();
        if last_resort {
            builder = builder.mark_as_last_resort();
        }
        let bundle = builder
            .build(
                BBA_PQ_MLS_CIPHERSUITE,
                &self.provider,
                &signer,
                self.credential_with_key.clone(),
            )
            .map_err(|e| CryptoError::Mls(format!("build KeyPackage failed: {e:?}")))?;
        let msg = MlsMessageOut::from(bundle.key_package().clone());
        msg.tls_serialize_detached()
            .map_err(|e| CryptoError::Mls(format!("serialize KeyPackage failed: {e:?}")))
    }

    /// Generate a CNSA 2.0 Level 5 RFC 9420 `KeyPackage` with an explicit `[not_before, not_after]`
    /// Unix-second lifetime window (useful for bounded validity windows and expiry tests).
    pub fn create_key_package_with_lifetime_bytes(
        &self,
        last_resort: bool,
        not_before_secs: u64,
        not_after_secs: u64,
    ) -> Result<Vec<u8>, CryptoError> {
        let signer = self.sig_keys.signer(self.provider.crypto());
        let mut builder = KeyPackage::builder()
            .key_package_lifetime(Lifetime::init(not_before_secs, not_after_secs));
        if last_resort {
            builder = builder.mark_as_last_resort();
        }
        let bundle = builder
            .build(
                BBA_PQ_MLS_CIPHERSUITE,
                &self.provider,
                &signer,
                self.credential_with_key.clone(),
            )
            .map_err(|e| CryptoError::Mls(format!("build KeyPackage failed: {e:?}")))?;
        let msg = MlsMessageOut::from(bundle.key_package().clone());
        msg.tls_serialize_detached()
            .map_err(|e| CryptoError::Mls(format!("serialize KeyPackage failed: {e:?}")))
    }

    /// Export a TLS-serialized RFC 9420 `GroupInfo` (with `external_pub`, without inline ratchet
    /// tree) paired with its separate TLS-serialized out-of-band `RatchetTree` for
    /// `PUT /v1/channels/{id}/mls/group-info`.
    pub fn export_group_info_and_tree_bytes(
        &self,
        group: &MlsGroup,
    ) -> Result<(Vec<u8>, Vec<u8>), CryptoError> {
        let prov = self.provider_for_group(group)?;
        let signer = self.sig_keys.signer(prov.crypto());
        let gi = group
            .export_group_info(prov.crypto(), &signer, false)
            .map_err(|e| CryptoError::Mls(format!("export GroupInfo failed: {e:?}")))?;
        let gi_bytes = gi
            .tls_serialize_detached()
            .map_err(|e| CryptoError::Mls(format!("serialize GroupInfo failed: {e:?}")))?;
        let tree_bytes = group
            .export_ratchet_tree()
            .tls_serialize_detached()
            .map_err(|e| CryptoError::Mls(format!("serialize RatchetTree failed: {e:?}")))?;
        Ok((gi_bytes, tree_bytes))
    }

    /// Export a TLS-serialized RFC 9420 `GroupInfo` carrying an inline ratchet tree and
    /// `external_pub` extension (convenient for small standalone groups).
    pub fn export_group_info_bytes(&self, group: &MlsGroup) -> Result<Vec<u8>, CryptoError> {
        let prov = self.provider_for_group(group)?;
        let signer = self.sig_keys.signer(prov.crypto());
        let gi = group
            .export_group_info(prov.crypto(), &signer, true)
            .map_err(|e| CryptoError::Mls(format!("export GroupInfo failed: {e:?}")))?;
        gi.tls_serialize_detached()
            .map_err(|e| CryptoError::Mls(format!("serialize GroupInfo failed: {e:?}")))
    }

    /// Validate TLS-serialized peer `KeyPackage`s AND verify every KeyPackage's BBA
    /// [`MlsDeviceBindingCredential`] against its expected certified `(agent_id, device_id,
    /// device_signing_pubkey)`, then stage an `Add` commit with out-of-band `RatchetTree`
    /// (`use_ratchet_tree_extension(false)` so `Welcome` stays small even at 2,000 leaves).
    ///
    /// Does **NOT** merge the pending commit locally: call [`Self::merge_pending_commit`] only
    /// after the server CAS commit succeeds, or [`Self::clear_pending_commit`] on `409 CONFLICT`
    /// so the caller can merge the winning commit from the parent epoch.
    pub fn stage_add_members_from_key_package_bytes(
        &self,
        group: &mut MlsGroup,
        targets: &[(&[u8], &ExpectedMlsDeviceIdentity)],
    ) -> Result<StagedMlsAddCommit, CryptoError> {
        if targets.is_empty() {
            return Err(CryptoError::Mls("add_members requires at least one KeyPackage".into()));
        }
        let prov = self.provider_for_group(group)?;
        let mut validated = Vec::with_capacity(targets.len());
        for (raw, expected) in targets {
            crate::mls_inspect::validate_key_package_wire_bounds(raw)?;
            let msg_in = MlsMessageIn::tls_deserialize_exact(raw)
                .map_err(|e| CryptoError::Mls(format!("deserialize KeyPackage failed: {e:?}")))?;
            let kp_in = match msg_in.extract() {
                MlsMessageBodyIn::KeyPackage(kp) => kp,
                other => {
                    return Err(CryptoError::Mls(format!(
                        "expected KeyPackage message, got {other:?}"
                    )));
                }
            };
            let kp = kp_in
                .validate(prov.crypto(), ProtocolVersion::Mls10)
                .map_err(|e| CryptoError::Mls(format!("validate KeyPackage failed: {e:?}")))?;
            let leaf = kp.leaf_node();
            verify_bound_mls_credential(
                leaf.credential().serialized_content(),
                expected.agent_id,
                expected.device_id,
                &expected.device_signing_pubkey,
                leaf.signature_key().as_slice(),
            )?;
            validated.push(kp);
        }
        let signer = self.sig_keys.signer(prov.crypto());
        let bundle = group
            .commit_builder()
            .propose_adds(validated)
            .load_psks(prov.storage())
            .map_err(|e| CryptoError::Mls(format!("commit_builder load_psks failed: {e:?}")))?
            .create_group_info(true)
            .use_ratchet_tree_extension(false)
            .build(prov.rand(), prov.crypto(), &signer, |_| true)
            .map_err(|e| CryptoError::Mls(format!("commit_builder build failed: {e:?}")))?
            .stage_commit(prov)
            .map_err(|e| CryptoError::Mls(format!("commit_builder stage_commit failed: {e:?}")))?;
        let commit_bytes = bundle
            .commit()
            .tls_serialize_detached()
            .map_err(|e| CryptoError::Mls(format!("serialize commit failed: {e:?}")))?;
        let welcome_msg = bundle
            .to_welcome_msg()
            .ok_or_else(|| CryptoError::Mls("Add commit did not produce Welcome".into()))?;
        let welcome_bytes = welcome_msg
            .tls_serialize_detached()
            .map_err(|e| CryptoError::Mls(format!("serialize welcome failed: {e:?}")))?;
        let gi = bundle
            .group_info()
            .ok_or_else(|| CryptoError::Mls("Add commit did not produce GroupInfo".into()))?;
        let group_info_bytes = MlsMessageOut::from(gi.clone())
            .tls_serialize_detached()
            .map_err(|e| CryptoError::Mls(format!("serialize GroupInfo failed: {e:?}")))?;
        let pending = group
            .pending_commit()
            .ok_or_else(|| CryptoError::Mls("missing pending commit after staging Add".into()))?;
        let staged_tree = pending
            .export_ratchet_tree(prov.crypto(), group.export_ratchet_tree())
            .map_err(|e| CryptoError::Mls(format!("export staged ratchet tree failed: {e:?}")))?
            .ok_or_else(|| CryptoError::Mls("staged commit lacked member ratchet tree".into()))?;
        let ratchet_tree_bytes = staged_tree
            .tls_serialize_detached()
            .map_err(|e| CryptoError::Mls(format!("serialize staged RatchetTree failed: {e:?}")))?;
        Ok(StagedMlsAddCommit {
            commit_bytes,
            welcome_bytes,
            group_info_bytes,
            ratchet_tree_bytes,
        })
    }

    /// Stage an RFC 9420 `Remove` commit removing the specified `(agent_id, device_id)` leaves
    /// (or empty slice to produce an update-only commit for negative testing) WITHOUT merging
    /// locally until the server CAS commit succeeds, returning the staged commit plus successor
    /// `GroupInfo` and out-of-band `RatchetTree` required by DS-bootstrapped channels.
    pub fn stage_remove_device_leaves_bytes(
        &self,
        group: &mut MlsGroup,
        targets: &[(u64, u64)],
    ) -> Result<StagedMlsRemoveCommit, CryptoError> {
        let prov = self.provider_for_group(group)?;
        let mut to_remove = Vec::with_capacity(targets.len());
        for member in group.members() {
            let parsed =
                MlsDeviceBindingCredential::from_bytes(member.credential.serialized_content())?;
            if targets.contains(&(parsed.agent_id, parsed.device_id)) {
                to_remove.push(member.index);
            }
        }
        let signer = self.sig_keys.signer(prov.crypto());
        let bundle = group
            .commit_builder()
            .propose_removals(to_remove)
            .load_psks(prov.storage())
            .map_err(|e| CryptoError::Mls(format!("remove commit load_psks failed: {e:?}")))?
            .create_group_info(true)
            .use_ratchet_tree_extension(false)
            .build(prov.rand(), prov.crypto(), &signer, |_| true)
            .map_err(|e| CryptoError::Mls(format!("remove commit build failed: {e:?}")))?
            .stage_commit(prov)
            .map_err(|e| CryptoError::Mls(format!("remove commit stage_commit failed: {e:?}")))?;
        let commit_bytes = bundle
            .commit()
            .tls_serialize_detached()
            .map_err(|e| CryptoError::Mls(format!("serialize remove commit failed: {e:?}")))?;
        let gi = bundle
            .group_info()
            .ok_or_else(|| CryptoError::Mls("Remove commit did not produce GroupInfo".into()))?;
        let group_info_bytes = MlsMessageOut::from(gi.clone())
            .tls_serialize_detached()
            .map_err(|e| CryptoError::Mls(format!("serialize GroupInfo failed: {e:?}")))?;
        let pending = group
            .pending_commit()
            .ok_or_else(|| CryptoError::Mls("missing pending commit after staging Remove".into()))?;
        let staged_tree = pending
            .export_ratchet_tree(prov.crypto(), group.export_ratchet_tree())
            .map_err(|e| CryptoError::Mls(format!("export staged ratchet tree failed: {e:?}")))?
            .ok_or_else(|| CryptoError::Mls("staged commit lacked member ratchet tree".into()))?;
        let ratchet_tree_bytes = staged_tree
            .tls_serialize_detached()
            .map_err(|e| CryptoError::Mls(format!("serialize staged RatchetTree failed: {e:?}")))?;
        Ok(StagedMlsRemoveCommit {
            commit_bytes,
            group_info_bytes,
            ratchet_tree_bytes,
        })
    }

    /// Merge a previously staged pending commit locally after the server CAS commit succeeds.
    pub fn merge_pending_commit(&self, group: &mut MlsGroup) -> Result<(), CryptoError> {
        let prov = self.provider_for_group(group)?;
        group
            .merge_pending_commit(prov)
            .map_err(|e| CryptoError::Mls(format!("merge_pending_commit failed: {e:?}")))
    }

    /// Discard a staged pending commit (e.g. after a server `409 CONFLICT` epoch race) so the
    /// group remains cleanly at its parent epoch and can merge the winning commit.
    pub fn clear_pending_commit(&self, group: &mut MlsGroup) -> Result<(), CryptoError> {
        let prov = self.provider_for_group(group)?;
        group
            .clear_pending_commit(prov.storage())
            .map_err(|e| CryptoError::Mls(format!("clear_pending_commit failed: {e:?}")))
    }

    /// Join an existing PQ-MLS group from a TLS-serialized RFC 9420 `Welcome` (plus optional
    /// out-of-band `RatchetTree` fetched alongside `GroupInfo`), verifying EVERY member leaf's
    /// BBA [`MlsDeviceBindingCredential`] via `resolve_device_pk` BEFORE entering the group.
    ///
    /// Staging runs strictly inside a disposable per-group `LibcruxMlsProvider` so a transient
    /// device-key lookup error NEVER consumes the local single-use `KeyPackage` in `self.provider`;
    /// consumption is committed atomically ONLY after credential verification, rollback checks,
    /// and group materialization all succeed, and the staged KeyPackage copy (including any
    /// reusable last-resort private init key) is scrubbed from `grp_provider` before adoption.
    ///
    /// Rollback & replay semantics:
    /// - Exact redelivery of a previously adopted Welcome (single-use OR last-resort KeyPackage)
    ///   when the live group is at or past that epoch: returns [`WelcomeJoinOutcome::AlreadyJoined`]
    ///   without mutating live ratchet state or returning a duplicate mutable `MlsGroup` handle.
    /// - Unseen same-epoch Welcome with an identical TLS-serialized `GroupContext`: also returns
    ///   [`WelcomeJoinOutcome::AlreadyJoined`] without duplicating handles.
    /// - Unseen delayed older-epoch Welcome or conflicting same-epoch `GroupContext`: rejected
    ///   fail-closed.
    /// - Newer epoch when already joined: rejected by default so an unexpected Welcome cannot
    ///   silently overwrite live state; call [`Self::rejoin_from_welcome_bytes`] when explicitly
    ///   authorizing a newer-epoch rejoin.
    pub fn join_from_welcome_bytes<F>(
        &mut self,
        welcome_bytes: &[u8],
        ratchet_tree_bytes: Option<&[u8]>,
        resolve_device_pk: F,
    ) -> Result<WelcomeJoinOutcome, CryptoError>
    where
        F: Fn(u64, u64) -> Option<Vec<u8>>,
    {
        self.join_from_welcome_bytes_inner(
            welcome_bytes,
            ratchet_tree_bytes,
            resolve_device_pk,
            false,
        )
    }

    /// Explicitly authorized newer-epoch rejoin from a TLS-serialized RFC 9420 `Welcome`.
    ///
    /// Identical to [`Self::join_from_welcome_bytes`] except that if this client is already joined
    /// to `group_id` at an older epoch (`welcome_epoch > existing_epoch`), replacing the live
    /// per-group provider is permitted strictly after every member leaf credential verifies.
    /// Stale/older Welcomes and conflicting same-epoch Welcomes remain unconditionally refused.
    pub fn rejoin_from_welcome_bytes<F>(
        &mut self,
        welcome_bytes: &[u8],
        ratchet_tree_bytes: Option<&[u8]>,
        resolve_device_pk: F,
    ) -> Result<WelcomeJoinOutcome, CryptoError>
    where
        F: Fn(u64, u64) -> Option<Vec<u8>>,
    {
        self.join_from_welcome_bytes_inner(
            welcome_bytes,
            ratchet_tree_bytes,
            resolve_device_pk,
            true,
        )
    }

    fn record_welcome_receipt(&mut self, welcome_sha384: [u8; 48], group_id: Vec<u8>, epoch: u64) {
        if self
            .welcome_receipts
            .iter()
            .any(|r| r.welcome_sha384 == welcome_sha384)
        {
            return;
        }
        if self.welcome_receipts.len() >= MAX_WELCOME_RECEIPTS {
            let _ = self.welcome_receipts.pop_front();
        }
        self.welcome_receipts.push_back(WelcomeReceipt {
            welcome_sha384,
            group_id,
            epoch,
        });
    }

    fn join_from_welcome_bytes_inner<F>(
        &mut self,
        welcome_bytes: &[u8],
        ratchet_tree_bytes: Option<&[u8]>,
        resolve_device_pk: F,
        allow_newer_rejoin: bool,
    ) -> Result<WelcomeJoinOutcome, CryptoError>
    where
        F: Fn(u64, u64) -> Option<Vec<u8>>,
    {
        let welcome_sha384 = sha384(welcome_bytes);
        if let Some(receipt) = self
            .welcome_receipts
            .iter()
            .find(|r| r.welcome_sha384 == welcome_sha384)
            .cloned()
        {
            let gid_obj = GroupId::from_slice(&receipt.group_id);
            let existing_ctx: Option<GroupContext> =
                if let Some(prov) = self.group_providers.get(&receipt.group_id) {
                    prov.storage()
                        .group_context(&gid_obj)
                        .map_err(|e| {
                            CryptoError::Mls(format!(
                                "read authoritative GroupContext failed: {e:?}"
                            ))
                        })?
                } else {
                    self.provider
                        .storage()
                        .group_context(&gid_obj)
                        .map_err(|e| {
                            CryptoError::Mls(format!("read default GroupContext failed: {e:?}"))
                        })?
                };
            if let Some(ctx) = existing_ctx
                && ctx.epoch().as_u64() >= receipt.epoch
            {
                return Ok(WelcomeJoinOutcome::AlreadyJoined {
                    group_id: receipt.group_id,
                    welcome_epoch: receipt.epoch,
                    current_epoch: ctx.epoch().as_u64(),
                });
            }
        }

        let parsed_welcome = crate::validate_welcome_wire_bounds(welcome_bytes)?;
        let msg_in = MlsMessageIn::tls_deserialize_exact(welcome_bytes)
            .map_err(|e| CryptoError::Mls(format!("deserialize Welcome failed: {e:?}")))?;
        let welcome = match msg_in.extract() {
            MlsMessageBodyIn::Welcome(w) => w,
            other => {
                return Err(CryptoError::Mls(format!(
                    "expected Welcome message, got {other:?}"
                )));
            }
        };
        let tree_in = match ratchet_tree_bytes {
            Some(raw) => Some(inspect_ratchet_tree(raw)?),
            None => None,
        };
        // Locate the matching KeyPackageBundle in `self.provider` WITHOUT mutating it yet so
        // transient lookup failures or rollback rejections never burn a single-use KeyPackage.
        let mut matched_kp: Option<(usize, KeyPackageRef, KeyPackageBundle)> = None;
        for (idx, secret) in welcome.secrets().iter().enumerate() {
            let kp_ref = secret.new_member();
            if let Some(bundle) = self
                .provider
                .storage()
                .key_package::<KeyPackageRef, KeyPackageBundle>(&kp_ref)
                .map_err(|e| CryptoError::Mls(format!("read local KeyPackage failed: {e:?}")))?
            {
                matched_kp = Some((idx, kp_ref, bundle));
                break;
            }
        }
        let (matched_idx, matched_ref, matched_bundle) = matched_kp.ok_or_else(|| {
            CryptoError::Mls("no local KeyPackage matches Welcome recipient".into())
        })?;
        // Decrypt `Welcome.encrypted_group_info` and validate its structural bounds (including any
        // embedded `0x0002` `ratchet_tree` extension) BEFORE `StagedWelcome::new_from_welcome`
        // runs OpenMLS's unrestricted `VerifiableGroupInfo::tls_deserialize`.
        let &(_kp_ref_bytes, kem_output, secret_ct) =
            parsed_welcome.secrets.get(matched_idx).ok_or_else(|| {
                CryptoError::Mls("Welcome secrets index mismatch".into())
            })?;
        verify_welcome_decrypted_group_info_bounds(
            self.provider.crypto(),
            welcome.ciphersuite(),
            matched_bundle.init_private_key().as_ref(),
            kem_output,
            secret_ct,
            parsed_welcome.encrypted_group_info,
        )?;
        let is_last_resort = matched_bundle.key_package().last_resort();

        let grp_provider = self.new_group_provider()?;
        grp_provider
            .storage()
            .write_key_package(&matched_ref, &matched_bundle)
            .map_err(|e| CryptoError::Mls(format!("stage local KeyPackage copy failed: {e:?}")))?;

        let join_cfg = MlsGroupJoinConfig::builder()
            .use_ratchet_tree_extension(false)
            .build();
        let staged = StagedWelcome::new_from_welcome(&grp_provider, &join_cfg, welcome, tree_in)
            .map_err(|e| CryptoError::Mls(format!("stage Welcome failed: {e:?}")))?;
        for member in staged.members() {
            verify_member_leaf_with_resolver(
                &member.credential,
                member.signature_key.as_slice(),
                &resolve_device_pk,
            )?;
        }

        let welcome_ctx = staged.group_context();
        let gid_obj = welcome_ctx.group_id().clone();
        let gid = gid_obj.as_slice().to_vec();
        let welcome_epoch = welcome_ctx.epoch();

        // Check authoritative existing group state BEFORE replacing `self.group_providers` or
        // deleting the local single-use KeyPackage.
        let existing_prov: Option<&LibcruxMlsProvider> = if let Some(prov) =
            self.group_providers.get(&gid)
        {
            Some(prov)
        } else if self
            .provider
            .storage()
            .group_context::<GroupId, GroupContext>(&gid_obj)
            .map_err(|e| CryptoError::Mls(format!("read default GroupContext failed: {e:?}")))?
            .is_some()
        {
            Some(&self.provider)
        } else {
            None
        };

        if let Some(prov) = existing_prov {
            let existing_ctx: GroupContext = prov
                .storage()
                .group_context(&gid_obj)
                .map_err(|e| {
                    CryptoError::Mls(format!("read authoritative GroupContext failed: {e:?}"))
                })?
                .ok_or_else(|| {
                    CryptoError::Mls(
                        "authoritative per-group provider is missing its GroupContext".into(),
                    )
                })?;
            match welcome_epoch.cmp(&existing_ctx.epoch()) {
                Ordering::Equal => {
                    let welcome_ctx_bytes = welcome_ctx.tls_serialize_detached().map_err(|e| {
                        CryptoError::Mls(format!("serialize Welcome GroupContext failed: {e:?}"))
                    })?;
                    let existing_ctx_bytes =
                        existing_ctx.tls_serialize_detached().map_err(|e| {
                            CryptoError::Mls(format!(
                                "serialize existing GroupContext failed: {e:?}"
                            ))
                        })?;
                    if welcome_ctx_bytes != existing_ctx_bytes {
                        return Err(CryptoError::Mls(
                            "refusing conflicting same-epoch Welcome with mismatched GroupContext"
                                .into(),
                        ));
                    }
                    // Idempotent same-epoch Welcome: never load or return a duplicate `MlsGroup`
                    // handle that could fork sender generations against the live handle.
                    let ep = welcome_epoch.as_u64();
                    self.record_welcome_receipt(welcome_sha384, gid.clone(), ep);
                    return Ok(WelcomeJoinOutcome::AlreadyJoined {
                        group_id: gid,
                        welcome_epoch: ep,
                        current_epoch: existing_ctx.epoch().as_u64(),
                    });
                }
                Ordering::Less => {
                    return Err(CryptoError::Mls(format!(
                        "refusing delayed Welcome rollback from epoch {} to {}",
                        existing_ctx.epoch().as_u64(),
                        welcome_epoch.as_u64()
                    )));
                }
                Ordering::Greater => {
                    if !allow_newer_rejoin {
                        return Err(CryptoError::Mls(format!(
                            "group already joined at epoch {}; explicit rejoin_from_welcome_bytes required to adopt epoch {}",
                            existing_ctx.epoch().as_u64(),
                            welcome_epoch.as_u64()
                        )));
                    }
                }
            }
        }

        let group = staged
            .into_group(&grp_provider)
            .map_err(|e| CryptoError::Mls(format!("enter group from Welcome failed: {e:?}")))?;
        // Scrub the staged KeyPackage copy from `grp_provider` BEFORE adopting it so reusable
        // last-resort KeyPackage private init keys remain exclusively in `self.provider`.
        grp_provider
            .storage()
            .delete_key_package(&matched_ref)
            .map_err(|e| {
                CryptoError::Mls(format!(
                    "scrub staged KeyPackage from group provider failed: {e:?}"
                ))
            })?;
        if !is_last_resort {
            self.provider
                .storage()
                .delete_key_package(&matched_ref)
                .map_err(|e| {
                    CryptoError::Mls(format!("consume local single-use KeyPackage failed: {e:?}"))
                })?;
        }
        if let Ok(Some(mut old_default)) = MlsGroup::load(self.provider.storage(), group.group_id())
        {
            let _ = old_default.delete(self.provider.storage());
        }
        self.group_providers.insert(gid.clone(), grp_provider);
        self.record_welcome_receipt(welcome_sha384, gid, welcome_epoch.as_u64());
        Ok(WelcomeJoinOutcome::Joined(group))
    }

    /// Stage an offline-admin RFC 9420 External Commit inside an isolated ephemeral
    /// `LibcruxMlsProvider` so that credential-verification failures or server `403`/`409`
    /// rejections NEVER pollute `self.provider.storage()`. Verifies EVERY existing and joining
    /// member leaf's BBA [`MlsDeviceBindingCredential`] via `resolve_device_pk` before returning.
    ///
    /// Call [`Self::promote_staged_external_commit`] ONLY after the server accepts the External
    /// Commit (`200 OK`); otherwise simply drop the returned [`StagedExternalCommit`].
    pub fn stage_external_commit_bytes<F>(
        &self,
        group_info_bytes: &[u8],
        ratchet_tree_bytes: Option<&[u8]>,
        resolve_device_pk: F,
    ) -> Result<StagedExternalCommit, CryptoError>
    where
        F: Fn(u64, u64) -> Option<Vec<u8>>,
    {
        crate::validate_group_info_wire_bounds(group_info_bytes)?;
        let msg_in = MlsMessageIn::tls_deserialize_exact(group_info_bytes)
            .map_err(|e| CryptoError::Mls(format!("deserialize GroupInfo failed: {e:?}")))?;
        let verifiable_gi = match msg_in.extract() {
            MlsMessageBodyIn::GroupInfo(gi) => gi,
            other => {
                return Err(CryptoError::Mls(format!(
                    "expected GroupInfo message, got {other:?}"
                )));
            }
        };
        let join_cfg = MlsGroupJoinConfig::builder()
            .use_ratchet_tree_extension(false)
            .build();
        let staging_provider = LibcruxMlsProvider::new()
            .map_err(|e| CryptoError::Mls(format!("init staging provider failed: {e:?}")))?;
        self.sig_keys
            .store(staging_provider.storage())
            .map_err(|e| CryptoError::Mls(format!("store staging sig_keys failed: {e:?}")))?;
        let signer = self.sig_keys.signer(staging_provider.crypto());
        let mut ext_builder = MlsGroup::external_commit_builder().with_config(join_cfg);
        if let Some(raw_tree) = ratchet_tree_bytes {
            ext_builder = ext_builder.with_ratchet_tree(inspect_ratchet_tree(raw_tree)?);
        }
        let (group, commit_bundle) = ext_builder
            .build_group(
                &staging_provider,
                verifiable_gi,
                self.credential_with_key.clone(),
            )
            .map_err(|e| {
                CryptoError::Mls(format!("external_commit_builder build_group failed: {e:?}"))
            })?
            .load_psks(staging_provider.storage())
            .map_err(|e| {
                CryptoError::Mls(format!("external_commit_builder load_psks failed: {e:?}"))
            })?
            .create_group_info(true)
            .use_ratchet_tree_extension(false)
            .build(
                staging_provider.rand(),
                staging_provider.crypto(),
                &signer,
                |_| true,
            )
            .map_err(|e| CryptoError::Mls(format!("external_commit_builder build failed: {e:?}")))?
            .finalize(&staging_provider)
            .map_err(|e| {
                CryptoError::Mls(format!("external_commit_builder finalize failed: {e:?}"))
            })?;
        for member in group.members() {
            verify_member_leaf_with_resolver(
                &member.credential,
                member.signature_key.as_slice(),
                &resolve_device_pk,
            )?;
        }
        let commit_bytes = commit_bundle
            .commit()
            .tls_serialize_detached()
            .map_err(|e| CryptoError::Mls(format!("serialize external commit failed: {e:?}")))?;
        let gi = group
            .export_group_info(staging_provider.crypto(), &signer, false)
            .map_err(|e| CryptoError::Mls(format!("export GroupInfo failed: {e:?}")))?;
        let new_gi_bytes = gi
            .tls_serialize_detached()
            .map_err(|e| CryptoError::Mls(format!("serialize GroupInfo failed: {e:?}")))?;
        let new_tree_bytes = group
            .export_ratchet_tree()
            .tls_serialize_detached()
            .map_err(|e| CryptoError::Mls(format!("serialize RatchetTree failed: {e:?}")))?;
        Ok(StagedExternalCommit {
            commit_bytes,
            group_info_bytes: new_gi_bytes,
            ratchet_tree_bytes: new_tree_bytes,
            group,
            staging_provider,
        })
    }

    /// Atomically adopt a verified [`StagedExternalCommit`] into `self.group_providers` after
    /// the server CAS External Commit succeeds (`200 OK`), refusing epoch rollbacks against any
    /// already-joined authoritative state and immediately retiring any prior per-group provider
    /// AND legacy default-storage state for `group_id` so prior epoch secrets cannot outlive a
    /// resync.
    pub fn promote_staged_external_commit(
        &mut self,
        staged: StagedExternalCommit,
    ) -> Result<MlsGroup, CryptoError> {
        let gid_obj = staged.group.group_id().clone();
        let gid = gid_obj.as_slice().to_vec();
        let existing_ctx: Option<GroupContext> = if let Some(prov) = self.group_providers.get(&gid)
        {
            prov.storage()
                .group_context(&gid_obj)
                .map_err(|e| {
                    CryptoError::Mls(format!("read authoritative GroupContext failed: {e:?}"))
                })?
        } else {
            self.provider
                .storage()
                .group_context(&gid_obj)
                .map_err(|e| CryptoError::Mls(format!("read default GroupContext failed: {e:?}")))?
        };
        if let Some(ctx) = existing_ctx
            && staged.group.epoch() <= ctx.epoch()
        {
            return Err(CryptoError::Mls(format!(
                "refusing External Commit rollback from epoch {} to {}",
                ctx.epoch().as_u64(),
                staged.group.epoch().as_u64()
            )));
        }
        if let Ok(Some(mut old_default)) =
            MlsGroup::load(self.provider.storage(), staged.group.group_id())
        {
            let _ = old_default.delete(self.provider.storage());
        }
        self.group_providers.insert(gid, staged.staging_provider);
        Ok(staged.group)
    }

    /// Convenience helper joining an existing PQ-MLS group via an offline-admin RFC 9420 External
    /// Commit using isolated staging and immediate single-owner promotion (for callers that do
    /// not need to defer promotion across a server CAS round-trip; if credential verification
    /// fails, existing group providers remain untouched). For live DS submissions, prefer
    /// [`Self::stage_external_commit_bytes`] followed by [`Self::promote_staged_external_commit`]
    /// only after `200 OK`.
    pub fn join_by_external_commit_bytes<F>(
        &mut self,
        group_info_bytes: &[u8],
        ratchet_tree_bytes: Option<&[u8]>,
        resolve_device_pk: F,
    ) -> Result<ExternalCommitWire, CryptoError>
    where
        F: Fn(u64, u64) -> Option<Vec<u8>>,
    {
        let staged =
            self.stage_external_commit_bytes(group_info_bytes, ratchet_tree_bytes, resolve_device_pk)?;
        let commit_bytes = staged.commit_bytes.clone();
        let group_info_bytes = staged.group_info_bytes.clone();
        let ratchet_tree_bytes = staged.ratchet_tree_bytes.clone();
        let group = self.promote_staged_external_commit(staged)?;
        Ok(ExternalCommitWire {
            group,
            commit_bytes,
            group_info_bytes,
            ratchet_tree_bytes,
        })
    }

    /// Process and merge a TLS-serialized RFC 9420 commit (regular or External Commit) fetched
    /// from `GET /v1/channels/{id}/mls/commits`, cryptographically binding EVERY staged proposal,
    /// committer leaf, AND required post-commit removal postcondition to BOTH `resolve_device_pk`
    /// AND the signed BBA ACL transition [`ExpectedMlsCommitTransition`] BEFORE calling
    /// `merge_staged_commit`.
    pub fn merge_verified_commit_bytes<F>(
        &self,
        group: &mut MlsGroup,
        commit_bytes: &[u8],
        expected: &ExpectedMlsCommitTransition,
        resolve_device_pk: F,
    ) -> Result<(), CryptoError>
    where
        F: Fn(u64, u64) -> Option<Vec<u8>>,
    {
        let prov = self.provider_for_group(group)?;
        crate::mls_inspect::validate_commit_message_wire_bounds(commit_bytes, false)?;
        verify_private_commit_plaintext_bounds(group, prov, commit_bytes)?;
        let msg_in = MlsMessageIn::tls_deserialize_exact(commit_bytes)
            .map_err(|e| CryptoError::Mls(format!("deserialize commit failed: {e:?}")))?;
        let proto = msg_in
            .try_into_protocol_message()
            .map_err(|e| CryptoError::Mls(format!("commit into protocol message failed: {e:?}")))?;
        let processed = group
            .process_message(prov, proto)
            .map_err(|e| CryptoError::Mls(format!("process commit failed: {e:?}")))?;
        let sender = processed.sender().clone();
        match processed.into_content() {
            ProcessedMessageContent::StagedCommitMessage(staged) => {
                if staged.psk_proposals().next().is_some() || staged.reinit_proposal().is_some() {
                    return Err(CryptoError::Mls(
                        "unexpected PSK or ReInit proposal in BBA MLS commit".into(),
                    ));
                }
                match &sender {
                    Sender::Member(leaf_idx) => {
                        let sender_leaf = group.public_group().leaf(*leaf_idx).ok_or_else(|| {
                            CryptoError::Mls("commit sender leaf missing from group".into())
                        })?;
                        let committer = verify_member_leaf_with_resolver(
                            sender_leaf.credential(),
                            sender_leaf.signature_key().as_slice(),
                            &resolve_device_pk,
                        )?;
                        if committer.agent_id != expected.committer_agent_id
                            || committer.device_id != expected.committer_device_id
                        {
                            return Err(CryptoError::Mls(format!(
                                "commit sender leaf ({}, {}) does not match signed BBA committer ({}, {})",
                                committer.agent_id,
                                committer.device_id,
                                expected.committer_agent_id,
                                expected.committer_device_id
                            )));
                        }
                        if let Some(leaf) = staged.update_path_leaf_node() {
                            let updated = verify_member_leaf_with_resolver(
                                leaf.credential(),
                                leaf.signature_key().as_slice(),
                                &resolve_device_pk,
                            )?;
                            if updated.agent_id != expected.committer_agent_id
                                || updated.device_id != expected.committer_device_id
                            {
                                return Err(CryptoError::Mls(
                                    "commit UpdatePath leaf changed committer BBA device identity"
                                        .into(),
                                ));
                            }
                        }
                    }
                    Sender::NewMemberCommit => {
                        if staged.add_proposals().next().is_some()
                            || staged.update_proposals().next().is_some()
                        {
                            return Err(CryptoError::Mls(
                                "External Commit may not contain Add or Update proposals".into(),
                            ));
                        }
                        let join_leaf = staged.update_path_leaf_node().ok_or_else(|| {
                            CryptoError::Mls("External Commit missing UpdatePath leaf node".into())
                        })?;
                        let joiner = verify_member_leaf_with_resolver(
                            join_leaf.credential(),
                            join_leaf.signature_key().as_slice(),
                            &resolve_device_pk,
                        )?;
                        if joiner.agent_id != expected.committer_agent_id
                            || joiner.device_id != expected.committer_device_id
                        {
                            return Err(CryptoError::Mls(format!(
                                "External Commit joining leaf ({}, {}) does not match signed BBA committer ({}, {})",
                                joiner.agent_id,
                                joiner.device_id,
                                expected.committer_agent_id,
                                expected.committer_device_id
                            )));
                        }
                    }
                    other => {
                        return Err(CryptoError::Mls(format!(
                            "unsupported MLS commit sender {other:?}"
                        )));
                    }
                }
                for add in staged.add_proposals() {
                    let leaf = add.add_proposal().key_package().leaf_node();
                    let added = verify_member_leaf_with_resolver(
                        leaf.credential(),
                        leaf.signature_key().as_slice(),
                        &resolve_device_pk,
                    )?;
                    if !expected.allowed_add_agents.contains(&added.agent_id) {
                        return Err(CryptoError::Mls(format!(
                            "staged Add leaf agent {} is not authorized by signed BBA add_agent_ids",
                            added.agent_id
                        )));
                    }
                }
                for upd in staged.update_proposals() {
                    let leaf = upd.update_proposal().leaf_node();
                    let updated = verify_member_leaf_with_resolver(
                        leaf.credential(),
                        leaf.signature_key().as_slice(),
                        &resolve_device_pk,
                    )?;
                    if let Sender::Member(prop_sender_idx) = upd.sender() {
                        let prior_leaf =
                            group.public_group().leaf(*prop_sender_idx).ok_or_else(|| {
                                CryptoError::Mls("Update proposal sender leaf missing".into())
                            })?;
                        let prior = MlsDeviceBindingCredential::from_bytes(
                            prior_leaf.credential().serialized_content(),
                        )?;
                        if prior.agent_id != updated.agent_id
                            || prior.device_id != updated.device_id
                        {
                            return Err(CryptoError::Mls(
                                "Update proposal attempted to change BBA device identity".into(),
                            ));
                        }
                    } else {
                        return Err(CryptoError::Mls(
                            "Update proposal must come from an existing group member".into(),
                        ));
                    }
                }
                let mut removed_indices = HashSet::new();
                for rem in staged.remove_proposals() {
                    let removed_idx = rem.remove_proposal().removed();
                    let removed_leaf = group
                        .public_group()
                        .leaf(removed_idx)
                        .ok_or_else(|| {
                            CryptoError::Mls("Remove proposal targets blank leaf".into())
                        })?;
                    let removed = MlsDeviceBindingCredential::from_bytes(
                        removed_leaf.credential().serialized_content(),
                    )?;
                    let allowed_by_agent = expected
                        .allowed_remove_agents
                        .contains(&removed.agent_id);
                    let allowed_by_device = expected.allowed_remove_device
                        == Some((removed.agent_id, removed.device_id));
                    let allowed_by_self_resync = matches!(sender, Sender::NewMemberCommit)
                        && removed.agent_id == expected.committer_agent_id
                        && removed.device_id == expected.committer_device_id;
                    if !allowed_by_agent && !allowed_by_device && !allowed_by_self_resync {
                        return Err(CryptoError::Mls(format!(
                            "staged Remove leaf ({}, {}) is not authorized by signed BBA ACL transition",
                            removed.agent_id, removed.device_id
                        )));
                    }
                    removed_indices.insert(removed_idx);
                }
                // Enforce required removal postconditions: EVERY existing leaf of a removed
                // account (`allowed_remove_agents`) or evicted device (`allowed_remove_device`)
                // MUST be removed from the resulting tree, and must NOT be re-introduced by an
                // Add or UpdatePath in the same commit.
                for member in group.public_group().members() {
                    let cred = MlsDeviceBindingCredential::from_bytes(
                        member.credential.serialized_content(),
                    )?;
                    let must_remove_agent = expected.allowed_remove_agents.contains(&cred.agent_id);
                    let must_remove_device =
                        expected.allowed_remove_device == Some((cred.agent_id, cred.device_id));
                    if (must_remove_agent || must_remove_device)
                        && !removed_indices.contains(&member.index)
                    {
                        return Err(CryptoError::Mls(format!(
                            "commit omitted required Remove for BBA leaf ({}, {})",
                            cred.agent_id, cred.device_id
                        )));
                    }
                }
                for add in staged.add_proposals() {
                    let leaf = add.add_proposal().key_package().leaf_node();
                    let added = MlsDeviceBindingCredential::from_bytes(
                        leaf.credential().serialized_content(),
                    )?;
                    if expected.allowed_remove_agents.contains(&added.agent_id)
                        || expected.allowed_remove_device == Some((added.agent_id, added.device_id))
                    {
                        return Err(CryptoError::Mls(format!(
                            "commit re-added removed BBA leaf ({}, {})",
                            added.agent_id, added.device_id
                        )));
                    }
                }
                group
                    .merge_staged_commit(prov, *staged)
                    .map_err(|e| CryptoError::Mls(format!("merge staged commit failed: {e:?}")))
            }
            other => Err(CryptoError::Mls(format!(
                "expected StagedCommitMessage, got {other:?}"
            ))),
        }
    }

    /// Process and merge a TLS-serialized RFC 9420 commit (regular or External Commit),
    /// verifying EVERY added or updated leaf's BBA [`MlsDeviceBindingCredential`] via
    /// `resolve_device_pk` BEFORE calling `merge_staged_commit`. When catching up from a BBA
    /// Delivery Service commit log (`MlsCommitViewDto`), prefer [`Self::merge_verified_commit_bytes`]
    /// so staged proposals are also bound to the signed BBA ACL transition.
    pub fn merge_commit_bytes<F>(
        &self,
        group: &mut MlsGroup,
        commit_bytes: &[u8],
        resolve_device_pk: F,
    ) -> Result<(), CryptoError>
    where
        F: Fn(u64, u64) -> Option<Vec<u8>>,
    {
        let prov = self.provider_for_group(group)?;
        crate::mls_inspect::validate_commit_message_wire_bounds(commit_bytes, false)?;
        verify_private_commit_plaintext_bounds(group, prov, commit_bytes)?;
        let msg_in = MlsMessageIn::tls_deserialize_exact(commit_bytes)
            .map_err(|e| CryptoError::Mls(format!("deserialize commit failed: {e:?}")))?;
        let proto = msg_in
            .try_into_protocol_message()
            .map_err(|e| CryptoError::Mls(format!("commit into protocol message failed: {e:?}")))?;
        let processed = group
            .process_message(prov, proto)
            .map_err(|e| CryptoError::Mls(format!("process commit failed: {e:?}")))?;
        match processed.into_content() {
            ProcessedMessageContent::StagedCommitMessage(staged) => {
                for add in staged.add_proposals() {
                    let leaf = add.add_proposal().key_package().leaf_node();
                    verify_member_leaf_with_resolver(
                        leaf.credential(),
                        leaf.signature_key().as_slice(),
                        &resolve_device_pk,
                    )?;
                }
                for upd in staged.update_proposals() {
                    let leaf = upd.update_proposal().leaf_node();
                    verify_member_leaf_with_resolver(
                        leaf.credential(),
                        leaf.signature_key().as_slice(),
                        &resolve_device_pk,
                    )?;
                }
                if let Some(leaf) = staged.update_path_leaf_node() {
                    verify_member_leaf_with_resolver(
                        leaf.credential(),
                        leaf.signature_key().as_slice(),
                        &resolve_device_pk,
                    )?;
                }
                group
                    .merge_staged_commit(prov, *staged)
                    .map_err(|e| CryptoError::Mls(format!("merge staged commit failed: {e:?}")))
            }
            other => Err(CryptoError::Mls(format!(
                "expected StagedCommitMessage, got {other:?}"
            ))),
        }
    }

    /// Encrypt an application message at the group's current PQ-MLS epoch into TLS wire bytes.
    pub fn encrypt_application_bytes(
        &self,
        group: &mut MlsGroup,
        plaintext: &[u8],
    ) -> Result<Vec<u8>, CryptoError> {
        let prov = self.provider_for_group(group)?;
        let signer = self.sig_keys.signer(prov.crypto());
        let msg = group
            .create_message(prov, &signer, plaintext)
            .map_err(|e| CryptoError::Mls(format!("create_message failed: {e:?}")))?;
        msg.tls_serialize_detached()
            .map_err(|e| CryptoError::Mls(format!("serialize application message failed: {e:?}")))
    }

    /// Decrypt TLS-serialized application message bytes at the group's current PQ-MLS epoch.
    pub fn decrypt_application_bytes(
        &self,
        group: &mut MlsGroup,
        ciphertext: &[u8],
    ) -> Result<Vec<u8>, CryptoError> {
        let prov = self.provider_for_group(group)?;
        // Enforce visible RFC 9420 §6.3 PrivateMessage framing and exact ContentType::Application
        // (1) BEFORE calling OpenMLS `process_message` so an adversarial PrivateMessage(Commit) or
        // PrivateMessage(Proposal) stuffed into an application-message channel can never trigger
        // unbounded Commit/Proposal deserialization inside `process_message`.
        let _ = crate::mls_inspect::validate_private_message_envelope(ciphertext, 1)?;
        let msg_in = MlsMessageIn::tls_deserialize_exact(ciphertext)
            .map_err(|e| CryptoError::Mls(format!("deserialize application message failed: {e:?}")))?;
        let proto = msg_in
            .try_into_protocol_message()
            .map_err(|e| CryptoError::Mls(format!("app msg into protocol message failed: {e:?}")))?;
        let processed = group
            .process_message(prov, proto)
            .map_err(|e| CryptoError::Mls(format!("process application message failed: {e:?}")))?;
        match processed.into_content() {
            ProcessedMessageContent::ApplicationMessage(app) => Ok(app.into_bytes()),
            other => Err(CryptoError::Mls(format!(
                "expected ApplicationMessage, got {other:?}"
            ))),
        }
    }
}
