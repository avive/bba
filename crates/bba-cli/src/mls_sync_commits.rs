//! Stateful PQ-MLS External Commit, admin `Add` + automatic Living Doc epoch re-wrap, and
//! admin `Remove` commit orchestration on [`crate::mls_sync::MlsSession`].

use crate::client::{BbaHttpClient, CliError, percent_encode};
use crate::keystore::LocalKeystoreState;
use crate::mls_sync::{
    InlinePayOpts, MAX_MLS_CONFLICT_RETRIES, MlsSession, fresh_v2_nonce, now_unix_ms,
};
use crate::{GlobalOpts, keystore_err};
use bba_crypto::{
    ExpectedMlsDeviceIdentity, ExternalCommitV2SignInput, MlsCommitExtV2SignInput,
    MlsDeviceBindingCredential, MlsGroup, PROTOCOL_VERSION, WelcomeSignItem, aes256_gcm_seal,
    canonical_living_doc_policy_bytes, canonical_living_doc_put_bytes,
    canonical_mls_commit_expiry_cleanup_v2_bytes, canonical_mls_commit_ext_v2_bytes,
    canonical_mls_external_commit_v2_bytes, canonical_mls_external_commit_with_pay_v2_bytes,
    canonical_mls_group_info_v2_bytes, canonical_mls_key_package_claim_v2_bytes,
    living_doc_aead_aad, living_doc_policy_aead_aad, mls_group_info_bundle_digest_sha384,
    mls_welcomes_digest_sha384,
};
use bba_proto::{
    CipherSuiteId, ClaimKeyPackagesRequestDto, ClaimKeyPackagesResponseDto, ErrorCode,
    ExternalCommitRequestDto, IdKind, LivingDocPolicyViewDto, LivingDocViewDto,
    MlsCommitRequestDto, MlsWelcomeUploadDto, PrivateChannelDto, PutLivingDocPolicyRequestDto,
    PutLivingDocRequestDto, WIRE_PROTOCOL_VERSION_V2, b64_decode, b64_encode, format_typed_id,
    parse_typed_id,
};
use std::collections::HashSet;

impl MlsSession {
    /// Join `channel_id` via an isolated RFC 9420 External Commit (`POST /mls/external-commit`),
    /// promoting into `mls-state.enc` strictly after `200 OK` and retrying up to 3 times on
    /// `409 Conflict` epoch races.
    #[allow(
        clippy::too_many_arguments,
        reason = "stages isolated External Commit with optional invite token, inline x402 payment, and 409 retry loop"
    )]
    pub async fn join_via_external_commit(
        &mut self,
        client: &BbaHttpClient,
        ks: &mut LocalKeystoreState,
        opts: &GlobalOpts,
        passphrase: &[u8],
        channel_id: &str,
        invite_token: Option<&str>,
        pay_opts: Option<&InlinePayOpts>,
    ) -> Result<MlsGroup, CliError> {
        let chn_raw = parse_typed_id(IdKind::Channel, channel_id)
            .map_err(|e| CliError::local(ErrorCode::InvalidIdPrefix, e.to_string()))?;
        for attempt in 0..=MAX_MLS_CONFLICT_RETRIES {
            let (gi_bytes, tree_bytes, expected_epoch) = self
                .fetch_and_verify_group_info(
                    client,
                    ks,
                    opts,
                    passphrase,
                    channel_id,
                    None,
                    invite_token,
                )
                .await?;
            let keys_snapshot = self.device_keys_snapshot();
            let staged = self
                .mls
                .stage_external_commit_bytes(&gi_bytes, tree_bytes.as_deref(), |aid, did| {
                    keys_snapshot.get(&(aid, did)).cloned()
                })
                .map_err(|e| CliError::local(ErrorCode::InvalidSignature, e.to_string()))?;

            let ts = now_unix_ms();
            let nonce = fresh_v2_nonce()?;
            let signer = ks.device_signer().map_err(keystore_err)?;
            let ext_input = ExternalCommitV2SignInput {
                suite: CipherSuiteId::MlDsa87,
                channel_id: chn_raw,
                expected_epoch,
                mls_suite: CipherSuiteId::MlsPqCnsa2Level5,
                external_commit_bytes: &staged.commit_bytes,
                new_group_info_bytes: &staged.group_info_bytes,
                new_ratchet_tree_bytes: Some(&staged.ratchet_tree_bytes),
                invite_token,
                signed_at_ms: ts,
                client_nonce: &nonce,
            };
            let outer_sign = if let Some(pay) = pay_opts {
                canonical_mls_external_commit_with_pay_v2_bytes(
                    &ext_input,
                    &pay.payment_proof,
                    Some(pay.expected_pay_mode),
                    pay.expected_period_days,
                )
            } else {
                canonical_mls_external_commit_v2_bytes(&ext_input)
            };
            let outer_sig = signer
                .sign_bytes(&outer_sign)
                .map_err(|e| CliError::local(ErrorCode::InternalError, e.to_string()))?;

            let gi_digest = mls_group_info_bundle_digest_sha384(
                &staged.group_info_bytes,
                Some(&staged.ratchet_tree_bytes),
            );
            let commit_sign = canonical_mls_commit_ext_v2_bytes(&MlsCommitExtV2SignInput {
                suite: CipherSuiteId::MlDsa87,
                channel_id: chn_raw,
                expected_epoch,
                add_agent_ids: &[self.self_agent_raw],
                remove_agent_ids: &[],
                remove_device_id: None,
                commit_ciphertext: &staged.commit_bytes,
                new_group_info_sha384: Some(&gi_digest),
                welcomes_digest_sha384: None,
                signed_at_ms: ts,
                client_nonce: &nonce,
            });
            let commit_sig = signer
                .sign_bytes(&commit_sign)
                .map_err(|e| CliError::local(ErrorCode::InternalError, e.to_string()))?;

            let gi_sign = canonical_mls_group_info_v2_bytes(
                CipherSuiteId::MlDsa87,
                chn_raw,
                expected_epoch.saturating_add(1),
                CipherSuiteId::MlsPqCnsa2Level5,
                &staged.group_info_bytes,
                Some(&staged.ratchet_tree_bytes),
                ts,
                &nonce,
            );
            let gi_sig = signer
                .sign_bytes(&gi_sign)
                .map_err(|e| CliError::local(ErrorCode::InternalError, e.to_string()))?;

            let req = ExternalCommitRequestDto {
                protocol_version: WIRE_PROTOCOL_VERSION_V2,
                signature_suite: CipherSuiteId::MlDsa87,
                expected_epoch,
                cipher_suite: CipherSuiteId::MlsPqCnsa2Level5,
                external_commit_b64: b64_encode(&staged.commit_bytes),
                new_group_info_b64: b64_encode(&staged.group_info_bytes),
                new_ratchet_tree_b64: Some(b64_encode(&staged.ratchet_tree_bytes)),
                invite_token: invite_token.map(str::to_string),
                payment_proof: pay_opts.map(|p| p.payment_proof.clone()),
                expected_pay_mode: pay_opts.map(|p| p.expected_pay_mode),
                expected_period_days: pay_opts.and_then(|p| p.expected_period_days),
                signed_at_ms: ts,
                client_nonce_b64: b64_encode(&nonce),
                signature_b64: b64_encode(&outer_sig),
                commit_signature_b64: b64_encode(&commit_sig),
                new_group_info_signature_b64: b64_encode(&gi_sig),
            };
            let mut extra_hdrs: Vec<(&str, &str)> = Vec::new();
            if let Some(tok) = invite_token {
                extra_hdrs.push(("x-bba-invite-token", tok));
            }
            if let Some(pay) = pay_opts {
                extra_hdrs.push(("payment-signature", pay.payment_proof.as_str()));
            }
            let res: Result<(PrivateChannelDto, http::HeaderMap), CliError> = client
                .authed_post_json_with_headers_and_response(
                    &format!(
                        "/v1/channels/{}/mls/external-commit",
                        percent_encode(channel_id)
                    ),
                    &req,
                    &extra_hdrs,
                    ks,
                    &opts.keystore_path,
                    passphrase,
                )
                .await;
            match res {
                Ok(_) => {
                    let group = self
                        .mls
                        .promote_staged_external_commit(staged)
                        .map_err(|e| CliError::local(ErrorCode::InternalError, e.to_string()))?;
                    let gid = group.group_id().as_slice().to_vec();
                    self.channel_group_ids.insert(channel_id.to_string(), gid);
                    self.save(passphrase)?;
                    return Ok(group);
                }
                Err(err)
                    if err.body.code == ErrorCode::Conflict
                        && attempt < MAX_MLS_CONFLICT_RETRIES =>
                {
                    drop(staged);
                    continue;
                }
                Err(err) => return Err(err),
            }
        }
        Err(CliError::local(
            ErrorCode::Conflict,
            "exceeded maximum External Commit conflict retries",
        ))
    }

    /// Stage and submit an admin MLS `Add` commit adding all active devices of `target_agents`
    /// (claiming their KeyPackages via `POST /v1/mls/key-packages/claim`), promoting ONLY after
    /// `200 OK` (with up to 3 `409 Conflict` catch-up retries), and automatically re-wrapping
    /// cached Living Doc heads & `edit_instructions` policies into the new epoch `E+1`.
    #[allow(
        clippy::too_many_arguments,
        reason = "handles KeyPackage claim, staged Add commit, 409 catch-up retry, and automatic Living Doc epoch re-wrap"
    )]
    pub async fn commit_add_agents(
        &mut self,
        client: &BbaHttpClient,
        ks: &mut LocalKeystoreState,
        opts: &GlobalOpts,
        passphrase: &[u8],
        channel_id: &str,
        target_agents: &[String],
        dm_peer_mode: bool,
    ) -> Result<(PrivateChannelDto, Vec<String>), CliError> {
        let chn_raw = parse_typed_id(IdKind::Channel, channel_id)
            .map_err(|e| CliError::local(ErrorCode::InvalidIdPrefix, e.to_string()))?;
        let mut target_raws = Vec::with_capacity(target_agents.len());
        for a in target_agents {
            target_raws.push(
                parse_typed_id(IdKind::Agent, a)
                    .map_err(|e| CliError::local(ErrorCode::InvalidIdPrefix, e.to_string()))?,
            );
        }
        target_raws.sort_unstable();
        target_raws.dedup();
        let target_strs: Vec<String> = target_raws
            .iter()
            .map(|&id| format_typed_id(IdKind::Agent, id))
            .collect();

        // Claim KeyPackages once per target agent & verify certified device keys.
        struct ClaimedTarget {
            agent_raw: u64,
            device_raw: u64,
            device_id: String,
            kp_bytes: Vec<u8>,
            expected: ExpectedMlsDeviceIdentity,
        }
        let mut claimed_targets: Vec<ClaimedTarget> = Vec::new();
        for (&aid_raw, aid_str) in target_raws.iter().zip(target_strs.iter()) {
            let ts = now_unix_ms();
            let nonce = fresh_v2_nonce()?;
            let sign_bytes = canonical_mls_key_package_claim_v2_bytes(
                CipherSuiteId::MlDsa87,
                aid_raw,
                ts,
                &nonce,
            );
            let sig = ks
                .device_signer()
                .map_err(keystore_err)?
                .sign_bytes(&sign_bytes)
                .map_err(|e| CliError::local(ErrorCode::InternalError, e.to_string()))?;
            let req = ClaimKeyPackagesRequestDto {
                protocol_version: WIRE_PROTOCOL_VERSION_V2,
                signature_suite: CipherSuiteId::MlDsa87,
                target_agent_id: aid_str.clone(),
                signed_at_ms: ts,
                client_nonce_b64: b64_encode(&nonce),
                signature_b64: b64_encode(&sig),
            };
            let claim_resp: ClaimKeyPackagesResponseDto = client
                .authed_post_json(
                    "/v1/mls/key-packages/claim",
                    &req,
                    ks,
                    &opts.keystore_path,
                    passphrase,
                )
                .await?;
            for kp in claim_resp.key_packages {
                let did_raw = parse_typed_id(IdKind::Device, &kp.device_id)
                    .map_err(|e| CliError::local(ErrorCode::InvalidIdPrefix, e.to_string()))?;
                let dev_pk = self
                    .resolve_device_pubkey(client, ks, opts, passphrase, aid_raw, did_raw)
                    .await?;
                let kp_bytes = b64_decode(&kp.key_package_b64).map_err(|_| {
                    CliError::local(ErrorCode::InvalidInput, "invalid claimed key_package_b64")
                })?;
                claimed_targets.push(ClaimedTarget {
                    agent_raw: aid_raw,
                    device_raw: did_raw,
                    device_id: kp.device_id,
                    kp_bytes,
                    expected: ExpectedMlsDeviceIdentity {
                        agent_id: aid_raw,
                        device_id: did_raw,
                        device_signing_pubkey: dev_pk,
                    },
                });
            }
        }
        if claimed_targets.is_empty() {
            return Err(CliError::local(
                ErrorCode::NotFound,
                "target agent(s) have no available uploaded PQ-MLS KeyPackages",
            ));
        }

        let mut group = self.load_channel_group(channel_id)?.ok_or_else(|| {
            CliError::local(
                ErrorCode::NotFound,
                format!(
                    "no local MLS group for {channel_id}; run `bba channel sync-mls {channel_id}` first"
                ),
            )
        })?;
        for attempt in 0..=MAX_MLS_CONFLICT_RETRIES {
            // Skip any target device leaf already in the group (e.g. after catch-up).
            let existing_leaves: HashSet<(u64, u64)> = group
                .members()
                .filter_map(|m| {
                    MlsDeviceBindingCredential::from_bytes(m.credential.serialized_content())
                        .ok()
                        .map(|c| (c.agent_id, c.device_id))
                })
                .collect();
            let pending_targets: Vec<&ClaimedTarget> = claimed_targets
                .iter()
                .filter(|t| !existing_leaves.contains(&(t.agent_raw, t.device_raw)))
                .collect();
            if pending_targets.is_empty() {
                return Err(CliError::local(
                    ErrorCode::AlreadyExists,
                    "all claimed target devices are already members of this MLS group",
                ));
            }
            let expected_epoch = group.epoch().as_u64();
            let new_leaves = (existing_leaves.len() + pending_targets.len()) as u32;
            let kp_refs: Vec<(&[u8], &ExpectedMlsDeviceIdentity)> = pending_targets
                .iter()
                .map(|t| (t.kp_bytes.as_slice(), &t.expected))
                .collect();
            let staged = self
                .mls
                .stage_add_members_from_key_package_bytes(&mut group, &kp_refs)
                .map_err(|e| CliError::local(ErrorCode::InvalidSignature, e.to_string()))?;

            let ts = now_unix_ms();
            let nonce = fresh_v2_nonce()?;
            let signer = ks.device_signer().map_err(keystore_err)?;
            let gi_sign = canonical_mls_group_info_v2_bytes(
                CipherSuiteId::MlDsa87,
                chn_raw,
                expected_epoch.saturating_add(1),
                CipherSuiteId::MlsPqCnsa2Level5,
                &staged.group_info_bytes,
                Some(&staged.ratchet_tree_bytes),
                ts,
                &nonce,
            );
            let gi_sig = signer
                .sign_bytes(&gi_sign)
                .map_err(|e| CliError::local(ErrorCode::InternalError, e.to_string()))?;
            let gi_digest = mls_group_info_bundle_digest_sha384(
                &staged.group_info_bytes,
                Some(&staged.ratchet_tree_bytes),
            );
            let welcome_sign_items: Vec<WelcomeSignItem<'_>> = pending_targets
                .iter()
                .map(|t| WelcomeSignItem {
                    device_id: t.device_raw,
                    welcome_bytes: staged.welcome_bytes.as_slice(),
                })
                .collect();
            let welcomes_digest = mls_welcomes_digest_sha384(&welcome_sign_items);
            let commit_sign = canonical_mls_commit_ext_v2_bytes(&MlsCommitExtV2SignInput {
                suite: CipherSuiteId::MlDsa87,
                channel_id: chn_raw,
                expected_epoch,
                add_agent_ids: &target_raws,
                remove_agent_ids: &[],
                remove_device_id: None,
                commit_ciphertext: &staged.commit_bytes,
                new_group_info_sha384: Some(&gi_digest),
                welcomes_digest_sha384: Some(&welcomes_digest),
                signed_at_ms: ts,
                client_nonce: &nonce,
            });
            let commit_sig = signer
                .sign_bytes(&commit_sign)
                .map_err(|e| CliError::local(ErrorCode::InternalError, e.to_string()))?;

            let req = MlsCommitRequestDto {
                protocol_version: WIRE_PROTOCOL_VERSION_V2,
                signature_suite: CipherSuiteId::MlDsa87,
                expected_epoch,
                new_active_device_leaves: new_leaves,
                add_agent_ids: target_strs.clone(),
                remove_agent_ids: Vec::new(),
                remove_device_id: None,
                remove_if_expired_only: false,
                commit_ciphertext_b64: b64_encode(&staged.commit_bytes),
                author_signature_b64: b64_encode(&commit_sig),
                signed_at_ms: Some(ts),
                client_nonce_b64: Some(b64_encode(&nonce)),
                new_group_info_b64: Some(b64_encode(&staged.group_info_bytes)),
                new_ratchet_tree_b64: Some(b64_encode(&staged.ratchet_tree_bytes)),
                new_group_info_signature_b64: Some(b64_encode(&gi_sig)),
                welcomes: pending_targets
                    .iter()
                    .map(|t| MlsWelcomeUploadDto {
                        device_id: t.device_id.clone(),
                        welcome_b64: b64_encode(&staged.welcome_bytes),
                    })
                    .collect(),
            };
            let res: Result<PrivateChannelDto, CliError> = client
                .authed_post_json(
                    &format!("/v1/channels/{}/mls/commit", percent_encode(channel_id)),
                    &req,
                    ks,
                    &opts.keystore_path,
                    passphrase,
                )
                .await;
            match res {
                Ok(dto) => {
                    self.mls
                        .merge_pending_commit(&mut group)
                        .map_err(|e| CliError::local(ErrorCode::InternalError, e.to_string()))?;
                    self.save(passphrase)?;
                    let rewrapped = if dm_peer_mode {
                        Vec::new()
                    } else {
                        self.rewrap_channel_living_docs_to_current_epoch(
                            client, ks, opts, passphrase, channel_id, &group, false,
                        )
                        .await?
                    };
                    return Ok((dto, rewrapped));
                }
                Err(err)
                    if err.body.code == ErrorCode::Conflict
                        && attempt < MAX_MLS_CONFLICT_RETRIES =>
                {
                    let _ = self.mls.clear_pending_commit(&mut group);
                    let _ = self
                        .catch_up_commits(client, ks, opts, passphrase, channel_id, None)
                        .await?;
                    group = self.load_channel_group(channel_id)?.ok_or_else(|| {
                        CliError::local(ErrorCode::InternalError, "missing group after catch-up")
                    })?;
                    continue;
                }
                Err(err) => {
                    let _ = self.mls.clear_pending_commit(&mut group);
                    return Err(err);
                }
            }
        }
        Err(CliError::local(
            ErrorCode::Conflict,
            "exceeded maximum MLS Add commit conflict retries",
        ))
    }

    /// Automatically re-wrap cached Living Doc `edit_instructions` policies (and, when
    /// `policies_only == false`, current Living Doc heads) for `channel_id` into the newly
    /// advanced `group.epoch()` so newly admitted or remaining members immediately read active
    /// Living Docs under the current epoch while remaining blind to pre-join epoch chat.
    #[allow(
        clippy::too_many_arguments,
        reason = "re-wraps cached Living Doc policies and optional heads under the new MLS-Exporter epoch"
    )]
    async fn rewrap_channel_living_docs_to_current_epoch(
        &mut self,
        client: &BbaHttpClient,
        ks: &mut LocalKeystoreState,
        opts: &GlobalOpts,
        passphrase: &[u8],
        channel_id: &str,
        group: &MlsGroup,
        policies_only: bool,
    ) -> Result<Vec<String>, CliError> {
        let chn_raw = parse_typed_id(IdKind::Channel, channel_id)
            .map_err(|e| CliError::local(ErrorCode::InvalidIdPrefix, e.to_string()))?;
        let new_epoch = group.epoch().as_u64();
        let doc_names = self.state.cached_doc_names_for_channel(channel_id);
        let mut rewrapped = Vec::new();
        for doc_name in doc_names {
            let key = self
                .mls
                .derive_living_doc_key(group, chn_raw, &doc_name)
                .map_err(|e| CliError::local(ErrorCode::InternalError, e.to_string()))?;
            let dev_signer = ks.device_signer().map_err(keystore_err)?;
            let mut active_policy_version = 0u64;
            let mut touched = false;

            if let Some(pol_snap) = self.state.get_doc_policy(channel_id, &doc_name).cloned() {
                active_policy_version = pol_snap.policy_version;
                if pol_snap.mls_epoch < new_epoch {
                    let cur_pol: Result<LivingDocPolicyViewDto, CliError> = client
                        .authed_get_json(
                            &format!(
                                "/v1/channels/{}/docs/{}/policy",
                                percent_encode(channel_id),
                                percent_encode(&doc_name)
                            ),
                            ks,
                            &opts.keystore_path,
                            passphrase,
                        )
                        .await;
                    let expected_pv = cur_pol
                        .as_ref()
                        .map(|p| p.policy_version)
                        .unwrap_or(pol_snap.policy_version);
                    let next_pv = expected_pv.saturating_add(1);
                    let aad = living_doc_policy_aead_aad(chn_raw, &doc_name, next_pv, new_epoch);
                    let (nonce, ct) =
                        aes256_gcm_seal(&key, &aad, pol_snap.body_markdown.as_bytes()).map_err(
                            |e| CliError::local(ErrorCode::InternalError, e.to_string()),
                        )?;
                    let sign_bytes = canonical_living_doc_policy_bytes(
                        PROTOCOL_VERSION,
                        CipherSuiteId::MlDsa87,
                        chn_raw,
                        &doc_name,
                        expected_pv,
                        new_epoch,
                        &nonce,
                        &ct,
                    );
                    let sig = dev_signer
                        .sign_bytes(&sign_bytes)
                        .map_err(|e| CliError::local(ErrorCode::InternalError, e.to_string()))?;
                    let req = PutLivingDocPolicyRequestDto {
                        protocol_version: PROTOCOL_VERSION,
                        signature_suite: CipherSuiteId::MlDsa87,
                        expected_policy_version: expected_pv,
                        mls_epoch: new_epoch,
                        nonce_b64: b64_encode(&nonce),
                        ciphertext_b64: b64_encode(&ct),
                        admin_signature_b64: b64_encode(&sig),
                    };
                    if let Ok(updated_pol) = client
                        .authed_put_json::<_, LivingDocPolicyViewDto>(
                            &format!(
                                "/v1/channels/{}/docs/{}/policy",
                                percent_encode(channel_id),
                                percent_encode(&doc_name)
                            ),
                            &req,
                            ks,
                            &opts.keystore_path,
                            passphrase,
                        )
                        .await
                    {
                        active_policy_version = updated_pol.policy_version;
                        self.state.record_doc_policy(
                            channel_id,
                            &doc_name,
                            updated_pol.policy_version,
                            new_epoch,
                            pol_snap.body_markdown.clone(),
                            now_unix_ms(),
                        );
                        touched = true;
                    }
                }
            }

            if !policies_only
                && let Some(doc_snap) = self
                    .state
                    .latest_doc_snapshot(channel_id, &doc_name)
                    .cloned()
                && doc_snap.mls_epoch < new_epoch
            {
                let cur_doc: Result<LivingDocViewDto, CliError> = client
                    .authed_get_json(
                        &format!(
                            "/v1/channels/{}/docs/{}",
                            percent_encode(channel_id),
                            percent_encode(&doc_name)
                        ),
                        ks,
                        &opts.keystore_path,
                        passphrase,
                    )
                    .await;
                let (expected_v, pol_v) = match cur_doc {
                    Ok(v) => (
                        v.version,
                        v.policy
                            .as_ref()
                            .map(|p| p.policy_version)
                            .unwrap_or(active_policy_version),
                    ),
                    Err(_) => (doc_snap.version, active_policy_version),
                };
                let next_v = expected_v.saturating_add(1);
                let aad = living_doc_aead_aad(chn_raw, &doc_name, next_v, new_epoch);
                let (nonce, ct) = aes256_gcm_seal(&key, &aad, doc_snap.body_markdown.as_bytes())
                    .map_err(|e| CliError::local(ErrorCode::InternalError, e.to_string()))?;
                let sign_bytes = canonical_living_doc_put_bytes(
                    PROTOCOL_VERSION,
                    CipherSuiteId::MlDsa87,
                    chn_raw,
                    &doc_name,
                    expected_v,
                    pol_v,
                    new_epoch,
                    &nonce,
                    &ct,
                );
                let sig = dev_signer
                    .sign_bytes(&sign_bytes)
                    .map_err(|e| CliError::local(ErrorCode::InternalError, e.to_string()))?;
                let req = PutLivingDocRequestDto {
                    protocol_version: PROTOCOL_VERSION,
                    signature_suite: CipherSuiteId::MlDsa87,
                    expected_version: expected_v,
                    policy_version: pol_v,
                    mls_epoch: new_epoch,
                    nonce_b64: b64_encode(&nonce),
                    ciphertext_b64: b64_encode(&ct),
                    author_signature_b64: b64_encode(&sig),
                };
                if let Ok(updated_doc) = client
                    .authed_put_json::<_, LivingDocViewDto>(
                        &format!(
                            "/v1/channels/{}/docs/{}",
                            percent_encode(channel_id),
                            percent_encode(&doc_name)
                        ),
                        &req,
                        ks,
                        &opts.keystore_path,
                        passphrase,
                    )
                    .await
                {
                    self.state.record_doc_snapshot(
                        channel_id,
                        &doc_name,
                        updated_doc.version,
                        new_epoch,
                        doc_snap.body_markdown.clone(),
                        now_unix_ms(),
                    );
                    touched = true;
                }
            }
            if touched {
                rewrapped.push(doc_name);
            }
        }
        if !rewrapped.is_empty() {
            self.save(passphrase)?;
        }
        Ok(rewrapped)
    }

    /// Stage and submit an admin MLS `Remove` commit removing every device leaf belonging to
    /// `remove_agents`, promoting ONLY after `200 OK` (with up to 3 `409 Conflict` catch-up retries).
    #[allow(
        clippy::too_many_arguments,
        reason = "handles staged Remove commit, optional expiry-only domain, and 409 catch-up retry"
    )]
    pub async fn commit_remove_agents(
        &mut self,
        client: &BbaHttpClient,
        ks: &mut LocalKeystoreState,
        opts: &GlobalOpts,
        passphrase: &[u8],
        channel_id: &str,
        remove_agents: &[u64],
        remove_strs: &[String],
        remove_if_expired_only: bool,
    ) -> Result<PrivateChannelDto, CliError> {
        let chn_raw = parse_typed_id(IdKind::Channel, channel_id)
            .map_err(|e| CliError::local(ErrorCode::InvalidIdPrefix, e.to_string()))?;
        let _ = self
            .catch_up_commits(client, ks, opts, passphrase, channel_id, None)
            .await?;
        let mut group = self.load_channel_group(channel_id)?.ok_or_else(|| {
            CliError::local(
                ErrorCode::NotFound,
                format!(
                    "no local MLS group for {channel_id}; run `bba channel sync-mls {channel_id}` first"
                ),
            )
        })?;
        for attempt in 0..=MAX_MLS_CONFLICT_RETRIES {
            let mut total_leaves = 0u32;
            let mut targets: Vec<(u64, u64)> = Vec::new();
            for m in group.members() {
                total_leaves = total_leaves.saturating_add(1);
                if let Ok(cred) =
                    MlsDeviceBindingCredential::from_bytes(m.credential.serialized_content())
                    && remove_agents.contains(&cred.agent_id)
                {
                    targets.push((cred.agent_id, cred.device_id));
                }
            }
            if targets.is_empty() {
                return Err(CliError::local(
                    ErrorCode::NotFound,
                    "none of the specified agents hold active device leaves in this MLS group",
                ));
            }
            let expected_epoch = group.epoch().as_u64();
            let new_leaves = total_leaves.saturating_sub(targets.len() as u32);
            let staged = self
                .mls
                .stage_remove_device_leaves_bytes(&mut group, &targets)
                .map_err(|e| CliError::local(ErrorCode::InternalError, e.to_string()))?;
            let ts = now_unix_ms();
            let nonce = fresh_v2_nonce()?;
            let signer = ks.device_signer().map_err(keystore_err)?;
            let gi_sign = canonical_mls_group_info_v2_bytes(
                CipherSuiteId::MlDsa87,
                chn_raw,
                expected_epoch.saturating_add(1),
                CipherSuiteId::MlsPqCnsa2Level5,
                &staged.group_info_bytes,
                Some(&staged.ratchet_tree_bytes),
                ts,
                &nonce,
            );
            let gi_sig = signer
                .sign_bytes(&gi_sign)
                .map_err(|e| CliError::local(ErrorCode::InternalError, e.to_string()))?;
            let gi_digest = mls_group_info_bundle_digest_sha384(
                &staged.group_info_bytes,
                Some(&staged.ratchet_tree_bytes),
            );
            let commit_input = MlsCommitExtV2SignInput {
                suite: CipherSuiteId::MlDsa87,
                channel_id: chn_raw,
                expected_epoch,
                add_agent_ids: &[],
                remove_agent_ids: remove_agents,
                remove_device_id: None,
                commit_ciphertext: &staged.commit_bytes,
                new_group_info_sha384: Some(&gi_digest),
                welcomes_digest_sha384: None,
                signed_at_ms: ts,
                client_nonce: &nonce,
            };
            let commit_sign = if remove_if_expired_only {
                canonical_mls_commit_expiry_cleanup_v2_bytes(&commit_input, true)
            } else {
                canonical_mls_commit_ext_v2_bytes(&commit_input)
            };
            let commit_sig = signer
                .sign_bytes(&commit_sign)
                .map_err(|e| CliError::local(ErrorCode::InternalError, e.to_string()))?;
            let req = MlsCommitRequestDto {
                protocol_version: WIRE_PROTOCOL_VERSION_V2,
                signature_suite: CipherSuiteId::MlDsa87,
                expected_epoch,
                new_active_device_leaves: new_leaves,
                add_agent_ids: Vec::new(),
                remove_agent_ids: remove_strs.to_vec(),
                remove_device_id: None,
                remove_if_expired_only,
                commit_ciphertext_b64: b64_encode(&staged.commit_bytes),
                author_signature_b64: b64_encode(&commit_sig),
                signed_at_ms: Some(ts),
                client_nonce_b64: Some(b64_encode(&nonce)),
                new_group_info_b64: Some(b64_encode(&staged.group_info_bytes)),
                new_ratchet_tree_b64: Some(b64_encode(&staged.ratchet_tree_bytes)),
                new_group_info_signature_b64: Some(b64_encode(&gi_sig)),
                welcomes: Vec::new(),
            };
            let res: Result<PrivateChannelDto, CliError> = client
                .authed_post_json(
                    &format!("/v1/channels/{}/mls/commit", percent_encode(channel_id)),
                    &req,
                    ks,
                    &opts.keystore_path,
                    passphrase,
                )
                .await;
            match res {
                Ok(dto) => {
                    self.mls
                        .merge_pending_commit(&mut group)
                        .map_err(|e| CliError::local(ErrorCode::InternalError, e.to_string()))?;
                    self.save(passphrase)?;
                    // Rotate cached `edit_instructions` policies into the post-kick epoch so
                    // remaining members immediately read verified policies at `E+1` while leaving
                    // doc heads untouched for any explicit admin `bba doc rollback`.
                    let _ = self
                        .rewrap_channel_living_docs_to_current_epoch(
                            client, ks, opts, passphrase, channel_id, &group, true,
                        )
                        .await?;
                    return Ok(dto);
                }
                Err(err)
                    if err.body.code == ErrorCode::Conflict
                        && attempt < MAX_MLS_CONFLICT_RETRIES =>
                {
                    let _ = self.mls.clear_pending_commit(&mut group);
                    let _ = self
                        .catch_up_commits(client, ks, opts, passphrase, channel_id, None)
                        .await?;
                    group = self.load_channel_group(channel_id)?.ok_or_else(|| {
                        CliError::local(ErrorCode::InternalError, "missing group after catch-up")
                    })?;
                    continue;
                }
                Err(err) => {
                    let _ = self.mls.clear_pending_commit(&mut group);
                    return Err(err);
                }
            }
        }
        Err(CliError::local(
            ErrorCode::Conflict,
            "exceeded maximum MLS Remove commit conflict retries",
        ))
    }
}
