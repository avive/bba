//! TLS-serialized RFC 9420 PQ-MLS Delivery Service wire helpers on [`MlsAgentClient`] for
//! KeyPackages (single-use & last-resort), staged `Add` + `Welcome` commits (without pre-CAS
//! merge), out-of-band `RatchetTree` + committer-signed `GroupInfo` export, offline-admin
//! `ExternalCommit` joins, epoch-authenticated application messages, BBA device-bound credential
//! verification across every leaf, and server-safe public MLS framing inspection.

use crate::{
    sha384, verify_bound_mls_credential, CryptoError, MlsAgentClient, MlsDeviceBindingCredential,
    BBA_PQ_MLS_CIPHERSUITE,
};
use openmls::prelude::tls_codec::{Deserialize as _, Serialize as _};
use openmls::prelude::*;
use openmls_libcrux_crypto::Provider as LibcruxMlsProvider;

/// Expected certified BBA device identity for verifying an MLS leaf's `MlsDeviceBindingCredential`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExpectedMlsDeviceIdentity {
    pub agent_id: u64,
    pub device_id: u64,
    pub device_signing_pubkey: Vec<u8>,
}

/// Public RFC 9420 `KeyPackage` framing metadata inspected by the Delivery Service without
/// accessing any private key material.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MlsKeyPackageMeta {
    /// Deterministic SHA-384 reference over the TLS-serialized `KeyPackage` for single-use dedup.
    pub key_package_ref_sha384: [u8; 48],
    pub cipher_suite_raw: u16,
    pub is_last_resort: bool,
}

/// Public RFC 9420 `GroupInfo` framing metadata inspected by the Delivery Service.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MlsGroupInfoMeta {
    pub group_id: Vec<u8>,
    pub epoch: u64,
    pub cipher_suite_raw: u16,
    pub has_inline_ratchet_tree: bool,
}

/// Public RFC 9420 External Commit `PublicMessage` framing metadata inspected by the Delivery Service.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MlsExternalCommitMeta {
    pub group_id: Vec<u8>,
    pub epoch: u64,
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

/// Outputs produced by joining an existing PQ-MLS group via an offline-admin RFC 9420 External
/// Commit, using out-of-band `RatchetTree` transfer alongside `GroupInfo`.
pub struct ExternalCommitWire {
    pub group: MlsGroup,
    pub commit_bytes: Vec<u8>,
    pub group_info_bytes: Vec<u8>,
    pub ratchet_tree_bytes: Vec<u8>,
}

/// Inspect a TLS-serialized RFC 9420 `KeyPackage` (`MlsMessageIn::KeyPackage`), validating its
/// wire framing, CNSA 2.0 Level-5 ciphersuite, and `LastResort` extension flag.
pub fn inspect_mls_key_package(raw: &[u8]) -> Result<MlsKeyPackageMeta, CryptoError> {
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
    let provider =
        LibcruxMlsProvider::new().map_err(|e| CryptoError::Mls(format!("init crypto failed: {e:?}")))?;
    let kp = kp_in
        .validate(provider.crypto(), ProtocolVersion::Mls10)
        .map_err(|e| CryptoError::Mls(format!("invalid KeyPackage signature or format: {e:?}")))?;
    let suite_raw: u16 = kp.ciphersuite().into();
    let expected_suite_raw: u16 = BBA_PQ_MLS_CIPHERSUITE.into();
    if suite_raw != expected_suite_raw {
        return Err(CryptoError::Mls(format!(
            "unsupported MLS KeyPackage ciphersuite 0x{suite_raw:04x}"
        )));
    }
    let key_package_ref_sha384 = sha384(raw);
    Ok(MlsKeyPackageMeta {
        key_package_ref_sha384,
        cipher_suite_raw: suite_raw,
        is_last_resort: kp.last_resort(),
    })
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

/// Validate a TLS-serialized out-of-band RFC 9420 `RatchetTreeIn`.
pub fn inspect_ratchet_tree(raw: &[u8]) -> Result<RatchetTreeIn, CryptoError> {
    RatchetTreeIn::tls_deserialize_exact(raw)
        .map_err(|e| CryptoError::Mls(format!("invalid TLS-serialized RatchetTree: {e:?}")))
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

    /// Export a TLS-serialized RFC 9420 `GroupInfo` (with `external_pub`, without inline ratchet
    /// tree) paired with its separate TLS-serialized out-of-band `RatchetTree` for
    /// `PUT /v1/channels/{id}/mls/group-info`.
    pub fn export_group_info_and_tree_bytes(
        &self,
        group: &MlsGroup,
    ) -> Result<(Vec<u8>, Vec<u8>), CryptoError> {
        let signer = self.sig_keys.signer(self.provider.crypto());
        let gi = group
            .export_group_info(self.provider.crypto(), &signer, false)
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
        let signer = self.sig_keys.signer(self.provider.crypto());
        let gi = group
            .export_group_info(self.provider.crypto(), &signer, true)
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
        let mut validated = Vec::with_capacity(targets.len());
        for (raw, expected) in targets {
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
                .validate(self.provider.crypto(), ProtocolVersion::Mls10)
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
        let signer = self.sig_keys.signer(self.provider.crypto());
        let bundle = group
            .commit_builder()
            .propose_adds(validated)
            .load_psks(self.provider.storage())
            .map_err(|e| CryptoError::Mls(format!("commit_builder load_psks failed: {e:?}")))?
            .create_group_info(true)
            .use_ratchet_tree_extension(false)
            .build(self.provider.rand(), self.provider.crypto(), &signer, |_| true)
            .map_err(|e| CryptoError::Mls(format!("commit_builder build failed: {e:?}")))?
            .stage_commit(&self.provider)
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
            .export_ratchet_tree(self.provider.crypto(), group.export_ratchet_tree())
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

    /// Merge a previously staged pending commit locally after the server CAS commit succeeds.
    pub fn merge_pending_commit(&self, group: &mut MlsGroup) -> Result<(), CryptoError> {
        group
            .merge_pending_commit(&self.provider)
            .map_err(|e| CryptoError::Mls(format!("merge_pending_commit failed: {e:?}")))
    }

    /// Discard a staged pending commit (e.g. after a server `409 CONFLICT` epoch race) so the
    /// group remains cleanly at its parent epoch and can merge the winning commit.
    pub fn clear_pending_commit(&self, group: &mut MlsGroup) -> Result<(), CryptoError> {
        group
            .clear_pending_commit(self.provider.storage())
            .map_err(|e| CryptoError::Mls(format!("clear_pending_commit failed: {e:?}")))
    }

    /// Join an existing PQ-MLS group from a TLS-serialized RFC 9420 `Welcome` (plus optional
    /// out-of-band `RatchetTree` fetched alongside `GroupInfo`), verifying EVERY member leaf's
    /// BBA [`MlsDeviceBindingCredential`] via `resolve_device_pk` BEFORE entering the group.
    pub fn join_from_welcome_bytes<F>(
        &self,
        welcome_bytes: &[u8],
        ratchet_tree_bytes: Option<&[u8]>,
        resolve_device_pk: F,
    ) -> Result<MlsGroup, CryptoError>
    where
        F: Fn(u64, u64) -> Option<Vec<u8>>,
    {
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
        let join_cfg = MlsGroupJoinConfig::builder()
            .use_ratchet_tree_extension(false)
            .build();
        let staged = StagedWelcome::new_from_welcome(&self.provider, &join_cfg, welcome, tree_in)
            .map_err(|e| CryptoError::Mls(format!("stage Welcome failed: {e:?}")))?;
        for member in staged.members() {
            verify_member_leaf_with_resolver(
                &member.credential,
                member.signature_key.as_slice(),
                &resolve_device_pk,
            )?;
        }
        staged
            .into_group(&self.provider)
            .map_err(|e| CryptoError::Mls(format!("enter group from Welcome failed: {e:?}")))
    }

    /// Join an existing PQ-MLS group via an offline-admin RFC 9420 External Commit using a
    /// TLS-serialized `GroupInfo` (and optional out-of-band `RatchetTree`) fetched from
    /// `GET /v1/channels/{id}/mls/group-info`. Verifies EVERY existing member leaf's BBA
    /// [`MlsDeviceBindingCredential`] via `resolve_device_pk` BEFORE returning the group.
    pub fn join_by_external_commit_bytes<F>(
        &self,
        group_info_bytes: &[u8],
        ratchet_tree_bytes: Option<&[u8]>,
        resolve_device_pk: F,
    ) -> Result<ExternalCommitWire, CryptoError>
    where
        F: Fn(u64, u64) -> Option<Vec<u8>>,
    {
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
        let signer = self.sig_keys.signer(self.provider.crypto());
        let mut ext_builder = MlsGroup::external_commit_builder().with_config(join_cfg);
        if let Some(raw_tree) = ratchet_tree_bytes {
            ext_builder = ext_builder.with_ratchet_tree(inspect_ratchet_tree(raw_tree)?);
        }
        let (group, commit_bundle) = ext_builder
            .build_group(&self.provider, verifiable_gi, self.credential_with_key.clone())
            .map_err(|e| {
                CryptoError::Mls(format!("external_commit_builder build_group failed: {e:?}"))
            })?
            .load_psks(self.provider.storage())
            .map_err(|e| {
                CryptoError::Mls(format!("external_commit_builder load_psks failed: {e:?}"))
            })?
            .create_group_info(true)
            .use_ratchet_tree_extension(false)
            .build(self.provider.rand(), self.provider.crypto(), &signer, |_| true)
            .map_err(|e| CryptoError::Mls(format!("external_commit_builder build failed: {e:?}")))?
            .finalize(&self.provider)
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
        let (new_gi_bytes, new_tree_bytes) = self.export_group_info_and_tree_bytes(&group)?;
        Ok(ExternalCommitWire {
            group,
            commit_bytes,
            group_info_bytes: new_gi_bytes,
            ratchet_tree_bytes: new_tree_bytes,
        })
    }

    /// Process and merge a TLS-serialized RFC 9420 commit (regular or External Commit) fetched
    /// from `GET /v1/channels/{id}/mls/commits`, verifying EVERY added or updated leaf's BBA
    /// [`MlsDeviceBindingCredential`] via `resolve_device_pk` BEFORE calling `merge_staged_commit`.
    pub fn merge_commit_bytes<F>(
        &self,
        group: &mut MlsGroup,
        commit_bytes: &[u8],
        resolve_device_pk: F,
    ) -> Result<(), CryptoError>
    where
        F: Fn(u64, u64) -> Option<Vec<u8>>,
    {
        let msg_in = MlsMessageIn::tls_deserialize_exact(commit_bytes)
            .map_err(|e| CryptoError::Mls(format!("deserialize commit failed: {e:?}")))?;
        let proto = msg_in
            .try_into_protocol_message()
            .map_err(|e| CryptoError::Mls(format!("commit into protocol message failed: {e:?}")))?;
        let processed = group
            .process_message(&self.provider, proto)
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
                    .merge_staged_commit(&self.provider, *staged)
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
        let signer = self.sig_keys.signer(self.provider.crypto());
        let msg = group
            .create_message(&self.provider, &signer, plaintext)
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
        let msg_in = MlsMessageIn::tls_deserialize_exact(ciphertext)
            .map_err(|e| CryptoError::Mls(format!("deserialize application message failed: {e:?}")))?;
        let proto = msg_in
            .try_into_protocol_message()
            .map_err(|e| CryptoError::Mls(format!("app msg into protocol message failed: {e:?}")))?;
        let processed = group
            .process_message(&self.provider, proto)
            .map_err(|e| CryptoError::Mls(format!("process application message failed: {e:?}")))?;
        match processed.into_content() {
            ProcessedMessageContent::ApplicationMessage(app) => Ok(app.into_bytes()),
            other => Err(CryptoError::Mls(format!(
                "expected ApplicationMessage, got {other:?}"
            ))),
        }
    }
}
