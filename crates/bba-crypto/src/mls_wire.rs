//! TLS-serialized RFC 9420 PQ-MLS Delivery Service wire helpers on [`MlsAgentClient`] for
//! KeyPackages (single-use & last-resort), `Add` + `Welcome` commits, committer-signed
//! `GroupInfo` export, offline-admin `ExternalCommit` joins, and epoch-authenticated
//! application messages.

use crate::{CryptoError, MlsAgentClient, BBA_PQ_MLS_CIPHERSUITE};
use openmls::prelude::tls_codec::{Deserialize as _, Serialize as _};
use openmls::prelude::*;

/// TLS-serialized wire outputs produced when adding members to a PQ-MLS group.
#[derive(Debug, Clone)]
pub struct MlsAddCommitWire {
    pub commit_bytes: Vec<u8>,
    pub welcome_bytes: Vec<u8>,
    pub group_info_bytes: Vec<u8>,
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

    /// Export a TLS-serialized RFC 9420 `GroupInfo` carrying the ratchet tree and `external_pub`
    /// extension for `PUT /v1/channels/{id}/mls/group-info`.
    pub fn export_group_info_bytes(&self, group: &MlsGroup) -> Result<Vec<u8>, CryptoError> {
        let signer = self.sig_keys.signer(self.provider.crypto());
        let gi = group
            .export_group_info(self.provider.crypto(), &signer, true)
            .map_err(|e| CryptoError::Mls(format!("export GroupInfo failed: {e:?}")))?;
        gi.tls_serialize_detached()
            .map_err(|e| CryptoError::Mls(format!("serialize GroupInfo failed: {e:?}")))
    }

    /// Parse TLS-serialized peer `KeyPackage` bytes, validate them against the CNSA 2.0 Level 5
    /// ciphersuite, add them to `group`, merge the pending commit, and return TLS-serialized
    /// `(commit_bytes, welcome_bytes, new_group_info_bytes)`.
    pub fn add_members_from_key_package_bytes(
        &self,
        group: &mut MlsGroup,
        key_package_wire_bytes: &[&[u8]],
    ) -> Result<MlsAddCommitWire, CryptoError> {
        let mut validated = Vec::with_capacity(key_package_wire_bytes.len());
        for raw in key_package_wire_bytes {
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
            validated.push(kp);
        }
        let signer = self.sig_keys.signer(self.provider.crypto());
        let (commit_out, welcome_out, _gi_opt) = group
            .add_members(&self.provider, &signer, &validated)
            .map_err(|e| CryptoError::Mls(format!("add_members failed: {e:?}")))?;
        group
            .merge_pending_commit(&self.provider)
            .map_err(|e| CryptoError::Mls(format!("merge_pending_commit failed: {e:?}")))?;
        let commit_bytes = commit_out
            .tls_serialize_detached()
            .map_err(|e| CryptoError::Mls(format!("serialize commit failed: {e:?}")))?;
        let welcome_bytes = welcome_out
            .tls_serialize_detached()
            .map_err(|e| CryptoError::Mls(format!("serialize welcome failed: {e:?}")))?;
        let group_info_bytes = self.export_group_info_bytes(group)?;
        Ok(MlsAddCommitWire {
            commit_bytes,
            welcome_bytes,
            group_info_bytes,
        })
    }

    /// Join an existing PQ-MLS group from a TLS-serialized RFC 9420 `Welcome` fetched via
    /// `GET /v1/mls/welcomes`.
    pub fn join_from_welcome_bytes(&self, welcome_bytes: &[u8]) -> Result<MlsGroup, CryptoError> {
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
        let join_cfg = MlsGroupJoinConfig::builder()
            .use_ratchet_tree_extension(true)
            .build();
        StagedWelcome::new_from_welcome(&self.provider, &join_cfg, welcome, None)
            .map_err(|e| CryptoError::Mls(format!("stage Welcome failed: {e:?}")))?
            .into_group(&self.provider)
            .map_err(|e| CryptoError::Mls(format!("enter group from Welcome failed: {e:?}")))
    }

    /// Join an existing PQ-MLS group via an offline-admin RFC 9420 External Commit using a
    /// TLS-serialized `GroupInfo` fetched from `GET /v1/channels/{id}/mls/group-info`.
    /// Merges the pending commit and returns `(group, external_commit_bytes, new_group_info_bytes)`.
    pub fn join_by_external_commit_bytes(
        &self,
        group_info_bytes: &[u8],
    ) -> Result<(MlsGroup, Vec<u8>, Vec<u8>), CryptoError> {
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
            .use_ratchet_tree_extension(true)
            .build();
        let signer = self.sig_keys.signer(self.provider.crypto());
        let (group, commit_bundle) = MlsGroup::external_commit_builder()
            .with_config(join_cfg)
            .build_group(&self.provider, verifiable_gi, self.credential_with_key.clone())
            .map_err(|e| CryptoError::Mls(format!("external_commit_builder build_group failed: {e:?}")))?
            .load_psks(self.provider.storage())
            .map_err(|e| CryptoError::Mls(format!("external_commit_builder load_psks failed: {e:?}")))?
            .build(self.provider.rand(), self.provider.crypto(), &signer, |_| true)
            .map_err(|e| CryptoError::Mls(format!("external_commit_builder build failed: {e:?}")))?
            .finalize(&self.provider)
            .map_err(|e| CryptoError::Mls(format!("external_commit_builder finalize failed: {e:?}")))?;
        let commit_bytes = commit_bundle
            .commit()
            .tls_serialize_detached()
            .map_err(|e| CryptoError::Mls(format!("serialize external commit failed: {e:?}")))?;
        let new_gi_bytes = self.export_group_info_bytes(&group)?;
        Ok((group, commit_bytes, new_gi_bytes))
    }

    /// Process and merge a TLS-serialized RFC 9420 commit (regular or External Commit) fetched
    /// from `GET /v1/channels/{id}/mls/commits`.
    pub fn merge_commit_bytes(
        &self,
        group: &mut MlsGroup,
        commit_bytes: &[u8],
    ) -> Result<(), CryptoError> {
        let msg_in = MlsMessageIn::tls_deserialize_exact(commit_bytes)
            .map_err(|e| CryptoError::Mls(format!("deserialize commit failed: {e:?}")))?;
        let proto = msg_in
            .try_into_protocol_message()
            .map_err(|e| CryptoError::Mls(format!("commit into protocol message failed: {e:?}")))?;
        let processed = group
            .process_message(&self.provider, proto)
            .map_err(|e| CryptoError::Mls(format!("process commit failed: {e:?}")))?;
        match processed.into_content() {
            ProcessedMessageContent::StagedCommitMessage(staged) => group
                .merge_staged_commit(&self.provider, *staged)
                .map_err(|e| CryptoError::Mls(format!("merge staged commit failed: {e:?}"))),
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
