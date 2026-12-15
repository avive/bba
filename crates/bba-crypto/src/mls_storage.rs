//! Zero-lock, zeroizing, deterministically serializable OpenMLS [`StorageProvider`] and
//! [`OpenMlsProvider`] backed by Cryspen's formally verified `libcrux` crypto provider.
//!
//! Replaces `openmls_memory_storage` (which uses `std::sync::RwLock` and `.unwrap()` panics)
//! inside [`crate::MlsAgentClient`] so encrypted local MLS state persistence (`mls-state.enc`)
//! can export and restore live per-group current-epoch OpenMLS state with zero locks, zero
//! panics, zero plaintext touching disk, and zeroization of every secret value on drop.

use crate::CryptoError;
use openmls_libcrux_crypto::CryptoProvider as LibcruxCryptoProvider;
use openmls_traits::OpenMlsProvider;
use openmls_traits::storage::{CURRENT_VERSION, Entity, StorageProvider, traits};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::atomic::{AtomicU64, Ordering};
use zeroize::{Zeroize as _, Zeroizing};

/// 1-byte codec prefix for JSON-encoded OpenMLS storage values (`MlsGroupJoinConfig`, whose
/// `PastEpochDeletionPolicy` uses `#[serde(untagged)]`).
pub const MLS_STORAGE_CODEC_JSON_V1: u8 = 0x00;

/// 1-byte OpenMLS-version-pinned (`openmls = "=0.10.0-rc.1"`) codec prefix for compact Postcard
/// binary encoding of all 17 Postcard-compatible OpenMLS storage entities and list containers.
///
/// Any future OpenMLS upgrade that changes a stored entity's serde layout MUST allocate a new
/// codec tag (`0x02`, ...) rather than deserializing `0x01` bytes into an altered struct.
pub const MLS_STORAGE_CODEC_POSTCARD_V1: u8 = 0x01;

const KEY_PACKAGE_LABEL: &[u8] = b"KeyPackage";
const PSK_LABEL: &[u8] = b"Psk";
const ENCRYPTION_KEY_PAIR_LABEL: &[u8] = b"EncryptionKeyPair";
const SIGNATURE_KEY_PAIR_LABEL: &[u8] = b"SignatureKeyPair";
const EPOCH_KEY_PAIRS_LABEL: &[u8] = b"EpochKeyPairs";

const TREE_LABEL: &[u8] = b"Tree";
const GROUP_CONTEXT_LABEL: &[u8] = b"GroupContext";
const INTERIM_TRANSCRIPT_HASH_LABEL: &[u8] = b"InterimTranscriptHash";
const CONFIRMATION_TAG_LABEL: &[u8] = b"ConfirmationTag";

const JOIN_CONFIG_LABEL: &[u8] = b"MlsGroupJoinConfig";
const OWN_LEAF_NODES_LABEL: &[u8] = b"OwnLeafNodes";
const GROUP_STATE_LABEL: &[u8] = b"GroupState";
const QUEUED_PROPOSAL_LABEL: &[u8] = b"QueuedProposal";
const PROPOSAL_QUEUE_REFS_LABEL: &[u8] = b"ProposalQueueRefs";
const OWN_LEAF_NODE_INDEX_LABEL: &[u8] = b"OwnLeafNodeIndex";
const EPOCH_SECRETS_LABEL: &[u8] = b"EpochSecrets";
const RESUMPTION_PSK_STORE_LABEL: &[u8] = b"ResumptionPsk";
const MESSAGE_SECRETS_LABEL: &[u8] = b"MessageSecrets";

/// Error returned by [`BbaMlsStorage`].
#[derive(thiserror::Error, Debug, Clone, PartialEq, Eq)]
pub enum BbaMlsStorageError {
    #[error("MLS storage serialization error: {0}")]
    Serialization(String),
    #[error("MLS storage concurrent borrow conflict")]
    BorrowConflict,
    #[error("missing queued proposal referenced by proposal queue")]
    MissingQueuedProposal,
}

impl From<serde_json::Error> for BbaMlsStorageError {
    fn from(err: serde_json::Error) -> Self {
        Self::Serialization(err.to_string())
    }
}

impl From<postcard::Error> for BbaMlsStorageError {
    fn from(err: postcard::Error) -> Self {
        Self::Serialization(err.to_string())
    }
}

/// Encode an OpenMLS storage entity with the `0x01` (`MLS_STORAGE_CODEC_POSTCARD_V1`) prefix
/// followed by exact Postcard binary bytes (`1.00x` raw byte size for `VLBytes` / `Vec<u8>`).
pub fn encode_postcard_storage_value<T: Serialize + ?Sized>(
    value: &T,
) -> Result<Vec<u8>, BbaMlsStorageError> {
    let encoded = Zeroizing::new(postcard::to_allocvec(value)?);
    let mut out = Vec::with_capacity(1 + encoded.len());
    out.push(MLS_STORAGE_CODEC_POSTCARD_V1);
    out.extend_from_slice(&encoded);
    Ok(out)
}

/// Encode an OpenMLS storage entity with the `0x00` (`MLS_STORAGE_CODEC_JSON_V1`) prefix
/// followed by compact UTF-8 JSON bytes (used strictly for `MlsGroupJoinConfig`).
pub fn encode_json_storage_value<T: Serialize + ?Sized>(
    value: &T,
) -> Result<Vec<u8>, BbaMlsStorageError> {
    let encoded = Zeroizing::new(serde_json::to_vec(value)?);
    let mut out = Vec::with_capacity(1 + encoded.len());
    out.push(MLS_STORAGE_CODEC_JSON_V1);
    out.extend_from_slice(&encoded);
    Ok(out)
}

/// Decode a codec-tagged OpenMLS storage value (`0x01` -> exact Postcard with zero trailing
/// bytes; `0x00` -> JSON). Rejects empty slices, trailing Postcard bytes, and untagged/unknown
/// leading bytes fail-closed.
pub fn decode_tagged_storage_value<T: DeserializeOwned>(
    raw: &[u8],
) -> Result<T, BbaMlsStorageError> {
    let Some((&tag, body)) = raw.split_first() else {
        return Err(BbaMlsStorageError::Serialization(
            "empty MLS storage value".into(),
        ));
    };
    match tag {
        MLS_STORAGE_CODEC_POSTCARD_V1 => {
            let (val, trailing) = postcard::take_from_bytes::<T>(body)?;
            if !trailing.is_empty() {
                return Err(BbaMlsStorageError::Serialization(format!(
                    "unexpected {} trailing byte(s) in Postcard MLS storage value",
                    trailing.len()
                )));
            }
            Ok(val)
        }
        MLS_STORAGE_CODEC_JSON_V1 => serde_json::from_slice(body).map_err(BbaMlsStorageError::from),
        other => Err(BbaMlsStorageError::Serialization(format!(
            "unsupported MLS storage codec tag 0x{other:02x}"
        ))),
    }
}

/// Coarse dirty-key classification for a single per-group [`BbaMlsStorage`].
///
/// Allows routine same-epoch message encryption/decryption to persist ONLY the small
/// `<grp_id>.secrets.enc` overlay when strictly `MessageSecrets` mutated, while guaranteeing that
/// any other key mutation triggers a full `<grp_id>.enc` rewrite.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MlsStorageDirtyState {
    /// No storage keys mutated since load or the last [`BbaMlsStorage::clear_dirty_keys`] call.
    Clean,
    /// Strictly live `MessageSecrets` key(s) mutated — eligible for `.secrets.enc` fast-path write.
    MessageSecretsOnly,
    /// At least one non-`MessageSecrets` key mutated (or `MessageSecrets` was deleted) — requires a
    /// full `<grp_id>.enc` write and unlinking any stale `.secrets.enc` overlay.
    FullGroup,
}

fn is_message_secrets_storage_key(key: &[u8]) -> bool {
    let ver_suffix = CURRENT_VERSION.to_be_bytes();
    key.starts_with(MESSAGE_SECRETS_LABEL)
        && key.len() > MESSAGE_SECRETS_LABEL.len() + ver_suffix.len()
        && key.ends_with(&ver_suffix)
}

/// One `(storage_key, encoded_value)` pair in an OpenMLS storage snapshot.
pub type MlsStorageEntry = (Vec<u8>, Vec<u8>);

/// Sorted key-value entries representing an isolated OpenMLS storage snapshot.
pub type MlsStorageEntries = Vec<MlsStorageEntry>;

/// Zero-lock, single-owner OpenMLS storage backed by `RefCell<BTreeMap<Vec<u8>, Vec<u8>>>`.
///
/// Every stored value buffer is scrubbed via [`zeroize::Zeroize`] on drop so ephemeral and
/// persisted OpenMLS secrets do not linger in process memory after use.
#[derive(Debug, Default)]
pub struct BbaMlsStorage {
    values: RefCell<BTreeMap<Vec<u8>, Vec<u8>>>,
    dirty_keys: RefCell<BTreeSet<Vec<u8>>>,
    tree_decode_count: AtomicU64,
}

impl Drop for BbaMlsStorage {
    fn drop(&mut self) {
        if let Ok(mut map) = self.values.try_borrow_mut() {
            for v in map.values_mut() {
                v.zeroize();
            }
            map.clear();
        }
        if let Ok(mut dirty) = self.dirty_keys.try_borrow_mut() {
            dirty.clear();
        }
    }
}

impl BbaMlsStorage {
    /// Construct an empty MLS storage map.
    #[must_use]
    pub fn new() -> Self {
        Self {
            values: RefCell::new(BTreeMap::new()),
            dirty_keys: RefCell::new(BTreeSet::new()),
            tree_decode_count: AtomicU64::new(0),
        }
    }

    /// Reconstruct MLS storage from previously exported key-value entries with an empty dirty set.
    #[must_use]
    pub fn from_entries(entries: MlsStorageEntries) -> Self {
        let mut map = BTreeMap::new();
        for (k, v) in entries {
            map.insert(k, v);
        }
        Self {
            values: RefCell::new(map),
            dirty_keys: RefCell::new(BTreeSet::new()),
            tree_decode_count: AtomicU64::new(0),
        }
    }

    /// Number of times this storage instance has deserialized a stored `Tree` entry.
    #[must_use]
    pub fn tree_decode_count(&self) -> u64 {
        self.tree_decode_count.load(Ordering::Relaxed)
    }

    /// Classify which keys mutated since construction or the last [`Self::clear_dirty_keys`].
    pub fn dirty_state(&self) -> Result<MlsStorageDirtyState, CryptoError> {
        let dirty = self
            .dirty_keys
            .try_borrow()
            .map_err(|_| CryptoError::Mls("MLS storage borrow conflict reading dirty keys".into()))?;
        if dirty.is_empty() {
            return Ok(MlsStorageDirtyState::Clean);
        }
        let values = self
            .values
            .try_borrow()
            .map_err(|_| CryptoError::Mls("MLS storage borrow conflict reading values".into()))?;
        if dirty
            .iter()
            .all(|k| is_message_secrets_storage_key(k) && values.contains_key(k))
        {
            Ok(MlsStorageDirtyState::MessageSecretsOnly)
        } else {
            Ok(MlsStorageDirtyState::FullGroup)
        }
    }

    /// Clear all recorded dirty keys after persisting this storage provider to disk.
    pub fn clear_dirty_keys(&self) -> Result<(), CryptoError> {
        let mut dirty = self
            .dirty_keys
            .try_borrow_mut()
            .map_err(|_| CryptoError::Mls("MLS storage borrow conflict clearing dirty keys".into()))?;
        dirty.clear();
        Ok(())
    }

    /// Export the single `MessageSecrets` `(storage_key, encoded_value)` entry for a per-group
    /// storage provider so routine sends/reads can persist `<grp_id>.secrets.enc` without
    /// rewriting the full ratchet tree.
    pub fn export_message_secrets_entry(&self) -> Result<Option<MlsStorageEntry>, CryptoError> {
        let values = self
            .values
            .try_borrow()
            .map_err(|_| CryptoError::Mls("MLS storage borrow conflict exporting message secrets".into()))?;
        let mut found: Option<(Vec<u8>, Vec<u8>)> = None;
        for (k, v) in values.iter() {
            if is_message_secrets_storage_key(k) {
                if found.is_some() {
                    return Err(CryptoError::Mls(
                        "isolated group MLS storage contains multiple MessageSecrets entries".into(),
                    ));
                }
                found = Some((k.clone(), v.clone()));
            }
        }
        Ok(found)
    }

    /// Overlay a persisted `<grp_id>.secrets.enc` `MessageSecrets` entry into this group's storage
    /// BEFORE `MlsGroup::load`, leaving `dirty_keys` untouched.
    pub fn overlay_message_secrets_entry(
        &self,
        key: Vec<u8>,
        value: Vec<u8>,
    ) -> Result<(), CryptoError> {
        if !is_message_secrets_storage_key(&key) {
            return Err(CryptoError::Mls(
                "refusing to overlay non-MessageSecrets key into group storage".into(),
            ));
        }
        if value.first() != Some(&MLS_STORAGE_CODEC_POSTCARD_V1) {
            return Err(CryptoError::Mls(
                "refusing to overlay MessageSecrets value without 0x01 Postcard codec tag".into(),
            ));
        }
        let mut values = self
            .values
            .try_borrow_mut()
            .map_err(|_| CryptoError::Mls("MLS storage borrow conflict overlaying message secrets".into()))?;
        if let Some(mut prev) = values.insert(key, value) {
            prev.zeroize();
        }
        Ok(())
    }

    /// Deterministically export every stored key-value entry in sorted key order.
    pub fn export_entries(&self) -> Result<MlsStorageEntries, CryptoError> {
        let map = self
            .values
            .try_borrow()
            .map_err(|_| CryptoError::Mls("MLS storage borrow conflict during export".into()))?;
        Ok(map.iter().map(|(k, v)| (k.clone(), v.clone())).collect())
    }

    /// Number of stored OpenMLS entries (useful for verifying forward-secret cleanup).
    #[must_use]
    pub fn entry_count(&self) -> usize {
        self.values.try_borrow().map_or(0, |m| m.len())
    }

    /// Visit raw serialized `KeyPackageBundle` values stored in this provider without cloning
    /// private key material out of storage.
    pub(crate) fn visit_key_package_values<F: FnMut(&[u8])>(&self, mut f: F) {
        let Ok(map) = self.values.try_borrow() else {
            return;
        };
        let ver_suffix = CURRENT_VERSION.to_be_bytes();
        for (k, v) in map.iter() {
            if k.starts_with(KEY_PACKAGE_LABEL)
                && k.len() > KEY_PACKAGE_LABEL.len() + ver_suffix.len()
                && k.ends_with(&ver_suffix)
            {
                f(v.as_slice());
            }
        }
    }

    fn write<const VERSION: u16>(
        &self,
        label: &[u8],
        key: &[u8],
        mut value: Vec<u8>,
    ) -> Result<(), BbaMlsStorageError> {
        let mut values = self
            .values
            .try_borrow_mut()
            .map_err(|_| BbaMlsStorageError::BorrowConflict)?;
        let mut dirty = self
            .dirty_keys
            .try_borrow_mut()
            .map_err(|_| BbaMlsStorageError::BorrowConflict)?;
        let storage_key = build_key_from_vec::<VERSION>(label, key);
        if values.get(&storage_key).map(Vec::as_slice) == Some(value.as_slice()) {
            value.zeroize();
            return Ok(());
        }
        dirty.insert(storage_key.clone());
        if let Some(mut prev) = values.insert(storage_key, value) {
            prev.zeroize();
        }
        Ok(())
    }

    fn append<const VERSION: u16>(
        &self,
        label: &[u8],
        key: &[u8],
        value: Vec<u8>,
    ) -> Result<(), BbaMlsStorageError> {
        let mut values = self
            .values
            .try_borrow_mut()
            .map_err(|_| BbaMlsStorageError::BorrowConflict)?;
        let mut dirty = self
            .dirty_keys
            .try_borrow_mut()
            .map_err(|_| BbaMlsStorageError::BorrowConflict)?;
        let storage_key = build_key_from_vec::<VERSION>(label, key);
        let mut list: Vec<Vec<u8>> = match values.get(&storage_key) {
            Some(existing) => decode_tagged_storage_value(existing)?,
            None => Vec::new(),
        };
        list.push(value);
        let encoded = encode_postcard_storage_value(&list)?;
        for item in &mut list {
            item.zeroize();
        }
        dirty.insert(storage_key.clone());
        if let Some(mut prev) = values.insert(storage_key, encoded) {
            prev.zeroize();
        }
        Ok(())
    }

    fn remove_item<const VERSION: u16>(
        &self,
        label: &[u8],
        key: &[u8],
        value: &[u8],
    ) -> Result<(), BbaMlsStorageError> {
        let mut values = self
            .values
            .try_borrow_mut()
            .map_err(|_| BbaMlsStorageError::BorrowConflict)?;
        let mut dirty = self
            .dirty_keys
            .try_borrow_mut()
            .map_err(|_| BbaMlsStorageError::BorrowConflict)?;
        let storage_key = build_key_from_vec::<VERSION>(label, key);
        let Some(existing) = values.get(&storage_key) else {
            return Ok(());
        };
        let mut list: Vec<Vec<u8>> = decode_tagged_storage_value(existing)?;
        if let Some(pos) = list.iter().position(|stored| stored.as_slice() == value) {
            let mut removed = list.remove(pos);
            removed.zeroize();
            let encoded = encode_postcard_storage_value(&list)?;
            for item in &mut list {
                item.zeroize();
            }
            dirty.insert(storage_key.clone());
            if let Some(mut prev) = values.insert(storage_key, encoded) {
                prev.zeroize();
            }
        } else {
            for item in &mut list {
                item.zeroize();
            }
        }
        Ok(())
    }

    fn read<const VERSION: u16, V: Entity<VERSION>>(
        &self,
        label: &[u8],
        key: &[u8],
    ) -> Result<Option<V>, BbaMlsStorageError> {
        let values = self
            .values
            .try_borrow()
            .map_err(|_| BbaMlsStorageError::BorrowConflict)?;
        let storage_key = build_key_from_vec::<VERSION>(label, key);
        match values.get(&storage_key) {
            Some(raw) => Ok(Some(decode_tagged_storage_value(raw)?)),
            None => Ok(None),
        }
    }

    fn read_list<const VERSION: u16, V: Entity<VERSION>>(
        &self,
        label: &[u8],
        key: &[u8],
    ) -> Result<Vec<V>, BbaMlsStorageError> {
        let values = self
            .values
            .try_borrow()
            .map_err(|_| BbaMlsStorageError::BorrowConflict)?;
        let storage_key = build_key_from_vec::<VERSION>(label, key);
        let raw_list: Vec<Vec<u8>> = match values.get(&storage_key) {
            Some(list_bytes) => decode_tagged_storage_value(list_bytes)?,
            None => Vec::new(),
        };
        raw_list
            .iter()
            .map(|item_bytes| decode_tagged_storage_value(item_bytes))
            .collect()
    }

    fn delete<const VERSION: u16>(
        &self,
        label: &[u8],
        key: &[u8],
    ) -> Result<(), BbaMlsStorageError> {
        let mut values = self
            .values
            .try_borrow_mut()
            .map_err(|_| BbaMlsStorageError::BorrowConflict)?;
        let mut dirty = self
            .dirty_keys
            .try_borrow_mut()
            .map_err(|_| BbaMlsStorageError::BorrowConflict)?;
        let storage_key = build_key_from_vec::<VERSION>(label, key);
        if let Some(mut prev) = values.remove(&storage_key) {
            prev.zeroize();
            dirty.insert(storage_key);
        }
        Ok(())
    }
}

fn build_key_from_vec<const V: u16>(label: &[u8], key: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(label.len() + key.len() + 2);
    out.extend_from_slice(label);
    out.extend_from_slice(key);
    out.extend_from_slice(&V.to_be_bytes());
    out
}

fn epoch_key_pairs_id(
    group_id: &impl traits::GroupId<CURRENT_VERSION>,
    epoch: &impl traits::EpochKey<CURRENT_VERSION>,
    leaf_index: u32,
) -> Result<Vec<u8>, BbaMlsStorageError> {
    let mut key = serde_json::to_vec(group_id)?;
    key.extend_from_slice(&serde_json::to_vec(epoch)?);
    key.extend_from_slice(&serde_json::to_vec(&leaf_index)?);
    Ok(key)
}

#[openmls_traits::maybe_async(AFIT)]
impl StorageProvider<CURRENT_VERSION> for BbaMlsStorage {
    type Error = BbaMlsStorageError;

    async fn queue_proposal<
        GroupId: traits::GroupId<CURRENT_VERSION>,
        ProposalRef: traits::ProposalRef<CURRENT_VERSION>,
        QueuedProposal: traits::QueuedProposal<CURRENT_VERSION>,
    >(
        &self,
        group_id: &GroupId,
        proposal_ref: &ProposalRef,
        proposal: &QueuedProposal,
    ) -> Result<(), Self::Error> {
        let prop_key = serde_json::to_vec(&(group_id, proposal_ref))?;
        let prop_val = encode_postcard_storage_value(proposal)?;
        self.write::<CURRENT_VERSION>(QUEUED_PROPOSAL_LABEL, &prop_key, prop_val)?;

        let gid_key = serde_json::to_vec(group_id)?;
        let ref_val = encode_postcard_storage_value(proposal_ref)?;
        self.append::<CURRENT_VERSION>(PROPOSAL_QUEUE_REFS_LABEL, &gid_key, ref_val)
    }

    async fn write_tree<
        GroupId: traits::GroupId<CURRENT_VERSION>,
        TreeSync: traits::TreeSync<CURRENT_VERSION>,
    >(
        &self,
        group_id: &GroupId,
        tree: &TreeSync,
    ) -> Result<(), Self::Error> {
        self.write::<CURRENT_VERSION>(
            TREE_LABEL,
            &serde_json::to_vec(group_id)?,
            encode_postcard_storage_value(tree)?,
        )
    }

    async fn write_interim_transcript_hash<
        GroupId: traits::GroupId<CURRENT_VERSION>,
        InterimTranscriptHash: traits::InterimTranscriptHash<CURRENT_VERSION>,
    >(
        &self,
        group_id: &GroupId,
        interim_transcript_hash: &InterimTranscriptHash,
    ) -> Result<(), Self::Error> {
        self.write::<CURRENT_VERSION>(
            INTERIM_TRANSCRIPT_HASH_LABEL,
            &serde_json::to_vec(group_id)?,
            encode_postcard_storage_value(interim_transcript_hash)?,
        )
    }

    async fn write_context<
        GroupId: traits::GroupId<CURRENT_VERSION>,
        GroupContext: traits::GroupContext<CURRENT_VERSION>,
    >(
        &self,
        group_id: &GroupId,
        group_context: &GroupContext,
    ) -> Result<(), Self::Error> {
        self.write::<CURRENT_VERSION>(
            GROUP_CONTEXT_LABEL,
            &serde_json::to_vec(group_id)?,
            encode_postcard_storage_value(group_context)?,
        )
    }

    async fn write_confirmation_tag<
        GroupId: traits::GroupId<CURRENT_VERSION>,
        ConfirmationTag: traits::ConfirmationTag<CURRENT_VERSION>,
    >(
        &self,
        group_id: &GroupId,
        confirmation_tag: &ConfirmationTag,
    ) -> Result<(), Self::Error> {
        self.write::<CURRENT_VERSION>(
            CONFIRMATION_TAG_LABEL,
            &serde_json::to_vec(group_id)?,
            encode_postcard_storage_value(confirmation_tag)?,
        )
    }

    async fn write_signature_key_pair<
        SignaturePublicKey: traits::SignaturePublicKey<CURRENT_VERSION>,
        SignatureKeyPair: traits::SignatureKeyPair<CURRENT_VERSION>,
    >(
        &self,
        public_key: &SignaturePublicKey,
        signature_key_pair: &SignatureKeyPair,
    ) -> Result<(), Self::Error> {
        self.write::<CURRENT_VERSION>(
            SIGNATURE_KEY_PAIR_LABEL,
            &serde_json::to_vec(public_key)?,
            encode_postcard_storage_value(signature_key_pair)?,
        )
    }

    async fn queued_proposal_refs<
        GroupId: traits::GroupId<CURRENT_VERSION>,
        ProposalRef: traits::ProposalRef<CURRENT_VERSION>,
    >(
        &self,
        group_id: &GroupId,
    ) -> Result<Vec<ProposalRef>, Self::Error> {
        self.read_list(PROPOSAL_QUEUE_REFS_LABEL, &serde_json::to_vec(group_id)?)
    }

    async fn queued_proposals<
        GroupId: traits::GroupId<CURRENT_VERSION>,
        ProposalRef: traits::ProposalRef<CURRENT_VERSION>,
        QueuedProposal: traits::QueuedProposal<CURRENT_VERSION>,
    >(
        &self,
        group_id: &GroupId,
    ) -> Result<Vec<(ProposalRef, QueuedProposal)>, Self::Error> {
        let refs: Vec<ProposalRef> =
            self.read_list(PROPOSAL_QUEUE_REFS_LABEL, &serde_json::to_vec(group_id)?)?;
        let mut out = Vec::with_capacity(refs.len());
        for proposal_ref in refs {
            let key = serde_json::to_vec(&(group_id, &proposal_ref))?;
            let proposal = self
                .read(QUEUED_PROPOSAL_LABEL, &key)?
                .ok_or(BbaMlsStorageError::MissingQueuedProposal)?;
            out.push((proposal_ref, proposal));
        }
        Ok(out)
    }

    async fn tree<
        GroupId: traits::GroupId<CURRENT_VERSION>,
        TreeSync: traits::TreeSync<CURRENT_VERSION>,
    >(
        &self,
        group_id: &GroupId,
    ) -> Result<Option<TreeSync>, Self::Error> {
        let res = self.read(TREE_LABEL, &serde_json::to_vec(group_id)?)?;
        if res.is_some() {
            self.tree_decode_count.fetch_add(1, Ordering::Relaxed);
        }
        Ok(res)
    }

    async fn group_context<
        GroupId: traits::GroupId<CURRENT_VERSION>,
        GroupContext: traits::GroupContext<CURRENT_VERSION>,
    >(
        &self,
        group_id: &GroupId,
    ) -> Result<Option<GroupContext>, Self::Error> {
        self.read(GROUP_CONTEXT_LABEL, &serde_json::to_vec(group_id)?)
    }

    async fn interim_transcript_hash<
        GroupId: traits::GroupId<CURRENT_VERSION>,
        InterimTranscriptHash: traits::InterimTranscriptHash<CURRENT_VERSION>,
    >(
        &self,
        group_id: &GroupId,
    ) -> Result<Option<InterimTranscriptHash>, Self::Error> {
        self.read(
            INTERIM_TRANSCRIPT_HASH_LABEL,
            &serde_json::to_vec(group_id)?,
        )
    }

    async fn confirmation_tag<
        GroupId: traits::GroupId<CURRENT_VERSION>,
        ConfirmationTag: traits::ConfirmationTag<CURRENT_VERSION>,
    >(
        &self,
        group_id: &GroupId,
    ) -> Result<Option<ConfirmationTag>, Self::Error> {
        self.read(CONFIRMATION_TAG_LABEL, &serde_json::to_vec(group_id)?)
    }

    async fn signature_key_pair<
        SignaturePublicKey: traits::SignaturePublicKey<CURRENT_VERSION>,
        SignatureKeyPair: traits::SignatureKeyPair<CURRENT_VERSION>,
    >(
        &self,
        public_key: &SignaturePublicKey,
    ) -> Result<Option<SignatureKeyPair>, Self::Error> {
        self.read(SIGNATURE_KEY_PAIR_LABEL, &serde_json::to_vec(public_key)?)
    }

    async fn write_key_package<
        HashReference: traits::HashReference<CURRENT_VERSION>,
        KeyPackage: traits::KeyPackage<CURRENT_VERSION>,
    >(
        &self,
        hash_ref: &HashReference,
        key_package: &KeyPackage,
    ) -> Result<(), Self::Error> {
        self.write::<CURRENT_VERSION>(
            KEY_PACKAGE_LABEL,
            &serde_json::to_vec(hash_ref)?,
            encode_postcard_storage_value(key_package)?,
        )
    }

    async fn write_psk<
        PskId: traits::PskId<CURRENT_VERSION>,
        PskBundle: traits::PskBundle<CURRENT_VERSION>,
    >(
        &self,
        psk_id: &PskId,
        psk: &PskBundle,
    ) -> Result<(), Self::Error> {
        self.write::<CURRENT_VERSION>(
            PSK_LABEL,
            &serde_json::to_vec(psk_id)?,
            encode_postcard_storage_value(psk)?,
        )
    }

    async fn write_encryption_key_pair<
        EncryptionKey: traits::EncryptionKey<CURRENT_VERSION>,
        HpkeKeyPair: traits::HpkeKeyPair<CURRENT_VERSION>,
    >(
        &self,
        public_key: &EncryptionKey,
        key_pair: &HpkeKeyPair,
    ) -> Result<(), Self::Error> {
        self.write::<CURRENT_VERSION>(
            ENCRYPTION_KEY_PAIR_LABEL,
            &serde_json::to_vec(public_key)?,
            encode_postcard_storage_value(key_pair)?,
        )
    }

    async fn key_package<
        KeyPackageRef: traits::HashReference<CURRENT_VERSION>,
        KeyPackage: traits::KeyPackage<CURRENT_VERSION>,
    >(
        &self,
        hash_ref: &KeyPackageRef,
    ) -> Result<Option<KeyPackage>, Self::Error> {
        self.read(KEY_PACKAGE_LABEL, &serde_json::to_vec(hash_ref)?)
    }

    async fn psk<
        PskBundle: traits::PskBundle<CURRENT_VERSION>,
        PskId: traits::PskId<CURRENT_VERSION>,
    >(
        &self,
        psk_id: &PskId,
    ) -> Result<Option<PskBundle>, Self::Error> {
        self.read(PSK_LABEL, &serde_json::to_vec(psk_id)?)
    }

    async fn encryption_key_pair<
        HpkeKeyPair: traits::HpkeKeyPair<CURRENT_VERSION>,
        EncryptionKey: traits::EncryptionKey<CURRENT_VERSION>,
    >(
        &self,
        public_key: &EncryptionKey,
    ) -> Result<Option<HpkeKeyPair>, Self::Error> {
        self.read(ENCRYPTION_KEY_PAIR_LABEL, &serde_json::to_vec(public_key)?)
    }

    async fn delete_signature_key_pair<
        SignaturePublicKey: traits::SignaturePublicKey<CURRENT_VERSION>,
    >(
        &self,
        public_key: &SignaturePublicKey,
    ) -> Result<(), Self::Error> {
        self.delete::<CURRENT_VERSION>(SIGNATURE_KEY_PAIR_LABEL, &serde_json::to_vec(public_key)?)
    }

    async fn delete_encryption_key_pair<EncryptionKey: traits::EncryptionKey<CURRENT_VERSION>>(
        &self,
        public_key: &EncryptionKey,
    ) -> Result<(), Self::Error> {
        self.delete::<CURRENT_VERSION>(ENCRYPTION_KEY_PAIR_LABEL, &serde_json::to_vec(public_key)?)
    }

    async fn delete_key_package<KeyPackageRef: traits::HashReference<CURRENT_VERSION>>(
        &self,
        hash_ref: &KeyPackageRef,
    ) -> Result<(), Self::Error> {
        self.delete::<CURRENT_VERSION>(KEY_PACKAGE_LABEL, &serde_json::to_vec(hash_ref)?)
    }

    async fn delete_psk<PskKey: traits::PskId<CURRENT_VERSION>>(
        &self,
        psk_id: &PskKey,
    ) -> Result<(), Self::Error> {
        self.delete::<CURRENT_VERSION>(PSK_LABEL, &serde_json::to_vec(psk_id)?)
    }

    async fn group_state<
        GroupState: traits::GroupState<CURRENT_VERSION>,
        GroupId: traits::GroupId<CURRENT_VERSION>,
    >(
        &self,
        group_id: &GroupId,
    ) -> Result<Option<GroupState>, Self::Error> {
        self.read(GROUP_STATE_LABEL, &serde_json::to_vec(group_id)?)
    }

    async fn write_group_state<
        GroupState: traits::GroupState<CURRENT_VERSION>,
        GroupId: traits::GroupId<CURRENT_VERSION>,
    >(
        &self,
        group_id: &GroupId,
        group_state: &GroupState,
    ) -> Result<(), Self::Error> {
        self.write::<CURRENT_VERSION>(
            GROUP_STATE_LABEL,
            &serde_json::to_vec(group_id)?,
            encode_postcard_storage_value(group_state)?,
        )
    }

    async fn delete_group_state<GroupId: traits::GroupId<CURRENT_VERSION>>(
        &self,
        group_id: &GroupId,
    ) -> Result<(), Self::Error> {
        self.delete::<CURRENT_VERSION>(GROUP_STATE_LABEL, &serde_json::to_vec(group_id)?)
    }

    async fn message_secrets<
        GroupId: traits::GroupId<CURRENT_VERSION>,
        MessageSecrets: traits::MessageSecrets<CURRENT_VERSION>,
    >(
        &self,
        group_id: &GroupId,
    ) -> Result<Option<MessageSecrets>, Self::Error> {
        self.read(MESSAGE_SECRETS_LABEL, &serde_json::to_vec(group_id)?)
    }

    async fn write_message_secrets<
        GroupId: traits::GroupId<CURRENT_VERSION>,
        MessageSecrets: traits::MessageSecrets<CURRENT_VERSION>,
    >(
        &self,
        group_id: &GroupId,
        message_secrets: &MessageSecrets,
    ) -> Result<(), Self::Error> {
        self.write::<CURRENT_VERSION>(
            MESSAGE_SECRETS_LABEL,
            &serde_json::to_vec(group_id)?,
            encode_postcard_storage_value(message_secrets)?,
        )
    }

    async fn delete_message_secrets<GroupId: traits::GroupId<CURRENT_VERSION>>(
        &self,
        group_id: &GroupId,
    ) -> Result<(), Self::Error> {
        self.delete::<CURRENT_VERSION>(MESSAGE_SECRETS_LABEL, &serde_json::to_vec(group_id)?)
    }

    async fn resumption_psk_store<
        GroupId: traits::GroupId<CURRENT_VERSION>,
        ResumptionPskStore: traits::ResumptionPskStore<CURRENT_VERSION>,
    >(
        &self,
        group_id: &GroupId,
    ) -> Result<Option<ResumptionPskStore>, Self::Error> {
        self.read(RESUMPTION_PSK_STORE_LABEL, &serde_json::to_vec(group_id)?)
    }

    async fn write_resumption_psk_store<
        GroupId: traits::GroupId<CURRENT_VERSION>,
        ResumptionPskStore: traits::ResumptionPskStore<CURRENT_VERSION>,
    >(
        &self,
        group_id: &GroupId,
        resumption_psk_store: &ResumptionPskStore,
    ) -> Result<(), Self::Error> {
        self.write::<CURRENT_VERSION>(
            RESUMPTION_PSK_STORE_LABEL,
            &serde_json::to_vec(group_id)?,
            encode_postcard_storage_value(resumption_psk_store)?,
        )
    }

    async fn delete_all_resumption_psk_secrets<GroupId: traits::GroupId<CURRENT_VERSION>>(
        &self,
        group_id: &GroupId,
    ) -> Result<(), Self::Error> {
        self.delete::<CURRENT_VERSION>(RESUMPTION_PSK_STORE_LABEL, &serde_json::to_vec(group_id)?)
    }

    async fn own_leaf_index<
        GroupId: traits::GroupId<CURRENT_VERSION>,
        LeafNodeIndex: traits::LeafNodeIndex<CURRENT_VERSION>,
    >(
        &self,
        group_id: &GroupId,
    ) -> Result<Option<LeafNodeIndex>, Self::Error> {
        self.read(OWN_LEAF_NODE_INDEX_LABEL, &serde_json::to_vec(group_id)?)
    }

    async fn write_own_leaf_index<
        GroupId: traits::GroupId<CURRENT_VERSION>,
        LeafNodeIndex: traits::LeafNodeIndex<CURRENT_VERSION>,
    >(
        &self,
        group_id: &GroupId,
        own_leaf_index: &LeafNodeIndex,
    ) -> Result<(), Self::Error> {
        self.write::<CURRENT_VERSION>(
            OWN_LEAF_NODE_INDEX_LABEL,
            &serde_json::to_vec(group_id)?,
            encode_postcard_storage_value(own_leaf_index)?,
        )
    }

    async fn delete_own_leaf_index<GroupId: traits::GroupId<CURRENT_VERSION>>(
        &self,
        group_id: &GroupId,
    ) -> Result<(), Self::Error> {
        self.delete::<CURRENT_VERSION>(OWN_LEAF_NODE_INDEX_LABEL, &serde_json::to_vec(group_id)?)
    }

    async fn group_epoch_secrets<
        GroupId: traits::GroupId<CURRENT_VERSION>,
        GroupEpochSecrets: traits::GroupEpochSecrets<CURRENT_VERSION>,
    >(
        &self,
        group_id: &GroupId,
    ) -> Result<Option<GroupEpochSecrets>, Self::Error> {
        self.read(EPOCH_SECRETS_LABEL, &serde_json::to_vec(group_id)?)
    }

    async fn write_group_epoch_secrets<
        GroupId: traits::GroupId<CURRENT_VERSION>,
        GroupEpochSecrets: traits::GroupEpochSecrets<CURRENT_VERSION>,
    >(
        &self,
        group_id: &GroupId,
        group_epoch_secrets: &GroupEpochSecrets,
    ) -> Result<(), Self::Error> {
        self.write::<CURRENT_VERSION>(
            EPOCH_SECRETS_LABEL,
            &serde_json::to_vec(group_id)?,
            encode_postcard_storage_value(group_epoch_secrets)?,
        )
    }

    async fn delete_group_epoch_secrets<GroupId: traits::GroupId<CURRENT_VERSION>>(
        &self,
        group_id: &GroupId,
    ) -> Result<(), Self::Error> {
        self.delete::<CURRENT_VERSION>(EPOCH_SECRETS_LABEL, &serde_json::to_vec(group_id)?)
    }

    async fn write_encryption_epoch_key_pairs<
        GroupId: traits::GroupId<CURRENT_VERSION>,
        EpochKey: traits::EpochKey<CURRENT_VERSION>,
        HpkeKeyPair: traits::HpkeKeyPair<CURRENT_VERSION>,
    >(
        &self,
        group_id: &GroupId,
        epoch: &EpochKey,
        leaf_index: u32,
        key_pairs: &[HpkeKeyPair],
    ) -> Result<(), Self::Error> {
        let key = epoch_key_pairs_id(group_id, epoch, leaf_index)?;
        let value = encode_postcard_storage_value(key_pairs)?;
        self.write::<CURRENT_VERSION>(EPOCH_KEY_PAIRS_LABEL, &key, value)
    }

    async fn encryption_epoch_key_pairs<
        GroupId: traits::GroupId<CURRENT_VERSION>,
        EpochKey: traits::EpochKey<CURRENT_VERSION>,
        HpkeKeyPair: traits::HpkeKeyPair<CURRENT_VERSION>,
    >(
        &self,
        group_id: &GroupId,
        epoch: &EpochKey,
        leaf_index: u32,
    ) -> Result<Vec<HpkeKeyPair>, Self::Error> {
        let key = epoch_key_pairs_id(group_id, epoch, leaf_index)?;
        let storage_key = build_key_from_vec::<CURRENT_VERSION>(EPOCH_KEY_PAIRS_LABEL, &key);
        let values = self
            .values
            .try_borrow()
            .map_err(|_| BbaMlsStorageError::BorrowConflict)?;
        match values.get(&storage_key) {
            Some(raw) => Ok(decode_tagged_storage_value(raw)?),
            None => Ok(Vec::new()),
        }
    }

    async fn delete_encryption_epoch_key_pairs<
        GroupId: traits::GroupId<CURRENT_VERSION>,
        EpochKey: traits::EpochKey<CURRENT_VERSION>,
    >(
        &self,
        group_id: &GroupId,
        epoch: &EpochKey,
        leaf_index: u32,
    ) -> Result<(), Self::Error> {
        let key = epoch_key_pairs_id(group_id, epoch, leaf_index)?;
        self.delete::<CURRENT_VERSION>(EPOCH_KEY_PAIRS_LABEL, &key)
    }

    async fn clear_proposal_queue<
        GroupId: traits::GroupId<CURRENT_VERSION>,
        ProposalRef: traits::ProposalRef<CURRENT_VERSION>,
    >(
        &self,
        group_id: &GroupId,
    ) -> Result<(), Self::Error> {
        let gid_key = serde_json::to_vec(group_id)?;
        let proposal_refs: Vec<ProposalRef> =
            self.read_list(PROPOSAL_QUEUE_REFS_LABEL, &gid_key)?;
        let mut values = self
            .values
            .try_borrow_mut()
            .map_err(|_| BbaMlsStorageError::BorrowConflict)?;
        let mut dirty = self
            .dirty_keys
            .try_borrow_mut()
            .map_err(|_| BbaMlsStorageError::BorrowConflict)?;
        for proposal_ref in proposal_refs {
            let key = serde_json::to_vec(&(group_id, proposal_ref))?;
            let storage_key = build_key_from_vec::<CURRENT_VERSION>(QUEUED_PROPOSAL_LABEL, &key);
            if let Some(mut prev) = values.remove(&storage_key) {
                prev.zeroize();
                dirty.insert(storage_key);
            }
        }
        let refs_key = build_key_from_vec::<CURRENT_VERSION>(PROPOSAL_QUEUE_REFS_LABEL, &gid_key);
        if let Some(mut prev) = values.remove(&refs_key) {
            prev.zeroize();
            dirty.insert(refs_key);
        }
        Ok(())
    }

    async fn mls_group_join_config<
        GroupId: traits::GroupId<CURRENT_VERSION>,
        MlsGroupJoinConfig: traits::MlsGroupJoinConfig<CURRENT_VERSION>,
    >(
        &self,
        group_id: &GroupId,
    ) -> Result<Option<MlsGroupJoinConfig>, Self::Error> {
        self.read(JOIN_CONFIG_LABEL, &serde_json::to_vec(group_id)?)
    }

    async fn write_mls_join_config<
        GroupId: traits::GroupId<CURRENT_VERSION>,
        MlsGroupJoinConfig: traits::MlsGroupJoinConfig<CURRENT_VERSION>,
    >(
        &self,
        group_id: &GroupId,
        config: &MlsGroupJoinConfig,
    ) -> Result<(), Self::Error> {
        self.write::<CURRENT_VERSION>(
            JOIN_CONFIG_LABEL,
            &serde_json::to_vec(group_id)?,
            encode_json_storage_value(config)?,
        )
    }

    async fn own_leaf_nodes<
        GroupId: traits::GroupId<CURRENT_VERSION>,
        LeafNode: traits::LeafNode<CURRENT_VERSION>,
    >(
        &self,
        group_id: &GroupId,
    ) -> Result<Vec<LeafNode>, Self::Error> {
        self.read_list(OWN_LEAF_NODES_LABEL, &serde_json::to_vec(group_id)?)
    }

    async fn append_own_leaf_node<
        GroupId: traits::GroupId<CURRENT_VERSION>,
        LeafNode: traits::LeafNode<CURRENT_VERSION>,
    >(
        &self,
        group_id: &GroupId,
        leaf_node: &LeafNode,
    ) -> Result<(), Self::Error> {
        self.append::<CURRENT_VERSION>(
            OWN_LEAF_NODES_LABEL,
            &serde_json::to_vec(group_id)?,
            encode_postcard_storage_value(leaf_node)?,
        )
    }

    async fn delete_own_leaf_nodes<GroupId: traits::GroupId<CURRENT_VERSION>>(
        &self,
        group_id: &GroupId,
    ) -> Result<(), Self::Error> {
        self.delete::<CURRENT_VERSION>(OWN_LEAF_NODES_LABEL, &serde_json::to_vec(group_id)?)
    }

    async fn delete_group_config<GroupId: traits::GroupId<CURRENT_VERSION>>(
        &self,
        group_id: &GroupId,
    ) -> Result<(), Self::Error> {
        self.delete::<CURRENT_VERSION>(JOIN_CONFIG_LABEL, &serde_json::to_vec(group_id)?)
    }

    async fn delete_tree<GroupId: traits::GroupId<CURRENT_VERSION>>(
        &self,
        group_id: &GroupId,
    ) -> Result<(), Self::Error> {
        self.delete::<CURRENT_VERSION>(TREE_LABEL, &serde_json::to_vec(group_id)?)
    }

    async fn delete_confirmation_tag<GroupId: traits::GroupId<CURRENT_VERSION>>(
        &self,
        group_id: &GroupId,
    ) -> Result<(), Self::Error> {
        self.delete::<CURRENT_VERSION>(CONFIRMATION_TAG_LABEL, &serde_json::to_vec(group_id)?)
    }

    async fn delete_context<GroupId: traits::GroupId<CURRENT_VERSION>>(
        &self,
        group_id: &GroupId,
    ) -> Result<(), Self::Error> {
        self.delete::<CURRENT_VERSION>(GROUP_CONTEXT_LABEL, &serde_json::to_vec(group_id)?)
    }

    async fn delete_interim_transcript_hash<GroupId: traits::GroupId<CURRENT_VERSION>>(
        &self,
        group_id: &GroupId,
    ) -> Result<(), Self::Error> {
        self.delete::<CURRENT_VERSION>(
            INTERIM_TRANSCRIPT_HASH_LABEL,
            &serde_json::to_vec(group_id)?,
        )
    }

    async fn remove_proposal<
        GroupId: traits::GroupId<CURRENT_VERSION>,
        ProposalRef: traits::ProposalRef<CURRENT_VERSION>,
    >(
        &self,
        group_id: &GroupId,
        proposal_ref: &ProposalRef,
    ) -> Result<(), Self::Error> {
        let gid_key = serde_json::to_vec(group_id)?;
        let ref_val = encode_postcard_storage_value(proposal_ref)?;
        self.remove_item::<CURRENT_VERSION>(PROPOSAL_QUEUE_REFS_LABEL, &gid_key, &ref_val)?;
        let prop_key = serde_json::to_vec(&(group_id, proposal_ref))?;
        self.delete::<CURRENT_VERSION>(QUEUED_PROPOSAL_LABEL, &prop_key)
    }
}

/// Zero-lock OpenMLS provider pairing Cryspen's formally verified `libcrux` crypto/RNG backend
/// with [`BbaMlsStorage`].
pub struct BbaMlsProvider {
    crypto: LibcruxCryptoProvider,
    storage: BbaMlsStorage,
}

impl BbaMlsProvider {
    /// Instantiate a fresh zero-lock PQ-MLS provider with empty storage.
    pub fn new() -> Result<Self, CryptoError> {
        let crypto = LibcruxCryptoProvider::new()
            .map_err(|e| CryptoError::Mls(format!("init libcrux crypto provider failed: {e:?}")))?;
        Ok(Self {
            crypto,
            storage: BbaMlsStorage::new(),
        })
    }

    /// Reconstruct a zero-lock PQ-MLS provider populated from persisted storage entries.
    pub fn from_entries(entries: MlsStorageEntries) -> Result<Self, CryptoError> {
        let crypto = LibcruxCryptoProvider::new()
            .map_err(|e| CryptoError::Mls(format!("init libcrux crypto provider failed: {e:?}")))?;
        Ok(Self {
            crypto,
            storage: BbaMlsStorage::from_entries(entries),
        })
    }
}

impl OpenMlsProvider for BbaMlsProvider {
    type CryptoProvider = LibcruxCryptoProvider;
    type RandProvider = LibcruxCryptoProvider;
    type StorageProvider = BbaMlsStorage;

    fn storage(&self) -> &Self::StorageProvider {
        &self.storage
    }

    fn crypto(&self) -> &Self::CryptoProvider {
        &self.crypto
    }

    fn rand(&self) -> &Self::RandProvider {
        &self.crypto
    }
}

/// Serializable receipt of an already-adopted RFC 9420 `Welcome` message (bounded `<= 1024`).
/// Positional-safe for binary encoding (zero `skip_serializing_if`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PersistedWelcomeReceipt {
    pub welcome_sha384: Vec<u8>,
    pub group_id: Vec<u8>,
    pub epoch: u64,
}

/// Serializable snapshot of one active OpenMLS group's isolated current-epoch provider state.
///
/// Stores strictly current-epoch live OpenMLS entries (`max_past_epochs(0)`): OpenMLS deletes
/// old chat epoch secrets on epoch advance so forward secrecy is preserved on disk.
#[derive(Clone, Serialize, Deserialize)]
pub struct PersistedMlsGroupSnapshot {
    pub group_id: Vec<u8>,
    pub entries: MlsStorageEntries,
}

impl Drop for PersistedMlsGroupSnapshot {
    fn drop(&mut self) {
        for (_, v) in &mut self.entries {
            v.zeroize();
        }
        self.entries.clear();
    }
}

impl std::fmt::Debug for PersistedMlsGroupSnapshot {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PersistedMlsGroupSnapshot")
            .field("group_id_len", &self.group_id.len())
            .field("entry_count", &self.entries.len())
            .finish()
    }
}

/// Complete serializable snapshot of an [`crate::MlsAgentClient`] suitable for encrypted at-rest
/// persistence inside `~/.bba/mls-state.enc` (`aad = b"bba-mls-state-v1"`).
#[derive(Clone, Serialize, Deserialize)]
pub struct PersistedMlsClientSnapshot {
    pub sig_keys_bytes: Vec<u8>,
    pub credential_identity_bytes: Vec<u8>,
    pub default_storage_entries: MlsStorageEntries,
    pub groups: Vec<PersistedMlsGroupSnapshot>,
    pub welcome_receipts: Vec<PersistedWelcomeReceipt>,
}

impl Drop for PersistedMlsClientSnapshot {
    fn drop(&mut self) {
        self.sig_keys_bytes.zeroize();
        for (_, v) in &mut self.default_storage_entries {
            v.zeroize();
        }
        self.default_storage_entries.clear();
        self.groups.clear();
    }
}

impl std::fmt::Debug for PersistedMlsClientSnapshot {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PersistedMlsClientSnapshot")
            .field("sig_keys", &"<redacted>")
            .field("credential_len", &self.credential_identity_bytes.len())
            .field("default_entry_count", &self.default_storage_entries.len())
            .field("group_count", &self.groups.len())
            .field("welcome_receipt_count", &self.welcome_receipts.len())
            .finish()
    }
}
