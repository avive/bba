//! Stateful PQ-MLS External Commit, admin `Add` + automatic Living Doc epoch re-wrap, and
//! admin `Remove` commit orchestration on [`crate::mls_sync::MlsSession`].

use crate::client::{
    BbaHttpClient, CliError, SettledAccessPassContext, TerminalDirectPayReceiptContext,
    percent_encode,
};
use crate::hooks_state::PrePayLedgerReceipt;
use crate::keystore::LocalKeystoreState;
use crate::mls_state::{PendingCommitReplayPayload, PendingLocalMlsCommit};
use crate::mls_sync::{
    InlinePayOpts, MAX_GROUP_INFO_RESPONSE_BYTES, MAX_MLS_CONFLICT_RETRIES, MlsSession,
    fresh_v2_nonce, now_unix_ms,
};
use crate::{GlobalOpts, keystore_err};
use bba_crypto::{
    ExpectedMlsDeviceIdentity, ExternalCommitV2SignInput, MlsCommitExtV2SignInput,
    MlsDeviceBindingCredential, MlsGroup, WelcomeSignItem, canonical_channel_pay_v2_bytes,
    canonical_mls_commit_expiry_cleanup_v2_bytes, canonical_mls_commit_ext_v2_bytes,
    canonical_mls_external_commit_v2_bytes, canonical_mls_external_commit_with_pay_v2_bytes,
    canonical_mls_group_info_v2_bytes, canonical_mls_key_package_claim_v2_bytes,
    mls_group_info_bundle_digest_sha384, mls_welcomes_digest_sha384, sha384,
};
use bba_proto::{
    GroupAccessPassDto, GroupDirectoryCardDto, CipherSuiteId, ClaimKeyPackagesRequestDto,
    ClaimKeyPackagesResponseDto, DirectPayKind, DirectPayReceiptLookupRequestDto,
    DirectoryJoinMode, ErrorCode, ExternalCommitRequestDto, IdKind, MlsCommitRequestDto,
    MlsWelcomeUploadDto, PayGroupAccessRequestDto, GroupDto, WIRE_PROTOCOL_VERSION_V2,
    b64_decode, b64_encode, format_typed_id, parse_typed_id,
};
use std::collections::{HashSet, VecDeque};

/// Server cap on device-addressed `Welcome` payloads per `POST /v1/groups/{id}/mls/commit`
/// (`MAX_WELCOMES_PER_COMMIT` in `bba-server`). Larger `hgy group add-member` commands split
/// automatically into sequential commits of at most this many devices.
const MAX_DEVICES_PER_ADD_COMMIT: usize = 64;

struct ClaimedAddTarget {
    agent_raw: u64,
    device_raw: u64,
    device_id: String,
    kp_bytes: Vec<u8>,
    expected: ExpectedMlsDeviceIdentity,
}

enum SingleAddBatchOutcome {
    Committed {
        dto: GroupDto,
        rewrapped: Vec<String>,
    },
    AlreadyPresent,
}

fn existing_group_leaves(group: &MlsGroup) -> HashSet<(u64, u64)> {
    group
        .members()
        .filter_map(|m| {
            MlsDeviceBindingCredential::from_bytes(m.credential.serialized_content())
                .ok()
                .map(|c| (c.agent_id, c.device_id))
        })
        .collect()
}

/// Outcome of [`MlsSession::commit_remove_agents`] after the MLS `Remove` commit has been
/// accepted by the server and best-effort Living Doc re-sealing has completed.
pub struct RemoveCommitOutcome {
    pub channel: GroupDto,
    pub rewrapped_docs: Vec<String>,
    pub skipped_docs: Vec<String>,
    pub rewrap_error: Option<CliError>,
}

fn reconciled_channel_dto(
    channel_id: &str,
    self_agent_id: &str,
    mls_epoch: u64,
    active_device_leaves: u32,
) -> GroupDto {
    GroupDto {
        group_id: channel_id.to_string(),
        owner_agent_id: self_agent_id.to_string(),
        member_agent_ids: Vec::new(),
        pending_invite_agent_ids: Vec::new(),
        active_device_leaves,
        mls_epoch,
        doc_edit_policy: bba_proto::LivingDocEditPolicy::AdminsOnly,
        public_directory_title: None,
        public_directory_description: None,
    }
}

/// Format the retry-without-proof CLI guidance command for `hgy group join` without echoing any
/// raw invite token secret into stderr logs.
pub(crate) fn channel_join_retry_without_proof_cmd(
    channel_id: &str,
    has_invite_token: bool,
) -> String {
    if has_invite_token {
        format!("hgy group join {channel_id} --invite-token <your-invite-token>")
    } else {
        format!("hgy group join {channel_id}")
    }
}

/// Return `true` when `err` is the server's payer-scoped retryable `409 CONFLICT`
/// (`settlement_pending=true`) response indicating an in-flight or uncertain `x402` settlement
/// hold for this caller.
pub(crate) fn is_settlement_pending_conflict(err: &CliError) -> bool {
    err.parsed_from_api_error
        && (err.server_http_status == Some(409) || err.body.code == ErrorCode::Conflict)
        && err
            .body
            .hint
            .as_deref()
            .is_some_and(|h| h.contains("settlement_pending=true"))
}

/// Read-only pre-payment join-eligibility check invoked by `hgy group join --payment-proof`
/// and `hgy social stream join --payment-proof` BEFORE calling `POST /v1/groups/{id}/access/pay`.
///
/// Refuses paying up front when the caller cannot join immediately after settlement:
/// - `request_to_join` directory channels or `request_to_join` invite links where the caller has
///   not yet been approved by an admin (directing them to wait for approval or use explicit
///   `hgy group pay`),
/// - channels whose epoch-0 `GroupInfo` has not been uploaded yet (`404 group_info not found`),
/// - `403 FORBIDDEN` states (bans, revoked devices, or `approval_required` `to_followers` streams),
/// - transient auth/rate-limit refusals (`401`/`429`) before any funds move.
///
/// Allows immediate settlement on `200 OK` (already admitted / SysOp invite / approved applicant),
/// `402 PAYMENT_REQUIRED` (co-admin invite, co-admin `direct_join` link, lapsed subscription, or
/// unpaid `paid_subscription` follower stream), payer-scoped `409 CONFLICT` with
/// `settlement_pending=true` (so retrying with the original `--payment-proof` reaches
/// `/access/pay` cleanly for reconciliation while competing proofs are rejected server-side before
/// broadcast), and affirmatively verified open paid directory
/// channels (`404` on `GroupInfo` paired with `200 OK` on `GET /directory?mode=facts_only`
/// showing `directory_join_mode != request_to_join`, empty `admin_agent_ids`, and a non-free
/// `pay_config`). Any directory error (`429`, `503`, transport failure) or non-qualifying `404`
/// fails closed before dispatch rather than falling through to `/access/pay`.
pub(crate) async fn ensure_channel_join_eligible_before_pay(
    client: &BbaHttpClient,
    ks: &mut LocalKeystoreState,
    opts: &GlobalOpts,
    passphrase: &[u8],
    channel_id: &str,
    invite_token: Option<&str>,
) -> Result<(), CliError> {
    let mut extra_hdrs: Vec<(&str, &str)> = Vec::new();
    if let Some(tok) = invite_token {
        extra_hdrs.push(("x-bba-invite-token", tok));
    }
    let gi_path = format!(
        "/v1/groups/{}/mls/group-info",
        percent_encode(channel_id)
    );
    match client
        .authed_get_json_with_headers_and_cap::<serde_json::Value>(
            &gi_path,
            &extra_hdrs,
            MAX_GROUP_INFO_RESPONSE_BYTES,
            ks,
            &opts.keystore_path,
            passphrase,
        )
        .await
    {
        Ok(_) => Ok(()),
        Err(e)
            if e.parsed_from_api_error
                && (e.server_http_status == Some(402)
                    || e.body.code == ErrorCode::PaymentRequired) =>
        {
            Ok(())
        }
        Err(e) if is_settlement_pending_conflict(&e) => Ok(()),
        Err(e)
            if e.parsed_from_api_error
                && (e.server_http_status == Some(404) || e.body.code == ErrorCode::NotFound) =>
        {
            if e.body.message.to_ascii_lowercase().contains("group_info") {
                return Err(e);
            }
            // After an ambiguous `404` on `GroupInfo`, require affirmative self-serve paid
            // directory eligibility before dispatching `/access/pay`. Propagate transient or
            // rate-limit directory errors (`429`/`503`/transport) fail-closed before dispatch, and
            // refuse non-discoverable or non-paid cards (`404` / free card) with the original
            // `404` error so pending `request_to_join` applicants (listed or unlisted) never spend
            // accidentally on `hgy group join --payment-proof`; explicit `hgy group pay`
            // remains the deliberate prepayment path.
            let dir_path = format!(
                "/v1/groups/{}/directory?mode=facts_only",
                percent_encode(channel_id)
            );
            let card = match client
                .get_json_with_headers::<GroupDirectoryCardDto>(&dir_path, None, &extra_hdrs)
                .await
            {
                Ok(card) => card,
                Err(dir_err)
                    if dir_err.parsed_from_api_error
                        && (dir_err.server_http_status == Some(404)
                            || dir_err.body.code == ErrorCode::NotFound) =>
                {
                    return Err(e);
                }
                Err(mut dir_err) => {
                    let retry_note = "join eligibility could not be verified before payment; nothing was paid — retry shortly";
                    dir_err.body.hint = Some(match dir_err.body.hint.take() {
                        Some(existing) if !existing.trim().is_empty() => {
                            format!("{existing}; {retry_note}")
                        }
                        _ => retry_note.to_string(),
                    });
                    return Err(dir_err);
                }
            };
            if card.directory_join_mode == DirectoryJoinMode::RequestToJoin
                || !card.owner_and_admin_ids.is_empty()
            {
                return Err(CliError::local(
                    ErrorCode::Forbidden,
                    format!(
                        "group {channel_id} requires admin approval before joining (`request_to_join`); wait for admin approval before running `hgy group join {channel_id} --payment-proof ...` (submit `hgy group join-request {channel_id}` first if you have not applied yet, or prepay explicitly via `hgy group pay {channel_id} --proof ...`)"
                    ),
                ));
            }
            if card
                .pay_config
                .as_ref()
                .is_some_and(|cfg| cfg.mode != bba_proto::GroupPayMode::Free)
            {
                Ok(())
            } else {
                Err(e)
            }
        }
        Err(mut e) => {
            if e.body.retryable
                || matches!(e.server_http_status, Some(429) | Some(500..=599))
                || !e.parsed_from_api_error
            {
                let retry_note = "join eligibility could not be verified before payment; nothing was paid — retry shortly";
                e.body.hint = Some(match e.body.hint.take() {
                    Some(existing) if !existing.trim().is_empty() => {
                        format!("{existing}; {retry_note}")
                    }
                    _ => retry_note.to_string(),
                });
            }
            Err(e)
        }
    }
}

/// Strictly read-only prior-receipt lookup (`POST /v1/payments/direct/receipt-lookup`) for
/// `ChannelPaidAccess` payments. Never invokes the facilitator, never reserves a hold, and never
/// dispatches a fresh payment. Returns `Ok(None)` on `404 NOT_FOUND` so callers proceed to the
/// live join/payment flow.
pub(crate) async fn lookup_channel_access_pay_receipt(
    client: &BbaHttpClient,
    ks: &mut LocalKeystoreState,
    opts: &GlobalOpts,
    passphrase: &[u8],
    channel_id: Option<&str>,
    target_agent_id: Option<&str>,
    payment_proof: &str,
) -> Result<Option<(GroupAccessPassDto, Option<String>)>, CliError> {
    let req = DirectPayReceiptLookupRequestDto {
        kind: DirectPayKind::ChannelPaidAccess,
        group_id: channel_id.map(str::to_string),
        target_agent_id: target_agent_id.map(str::to_string),
        payment_proof: payment_proof.to_string(),
    };
    match client
        .authed_post_json_with_headers_and_response::<_, GroupAccessPassDto>(
            "/v1/payments/direct/receipt-lookup",
            &req,
            &[],
            ks,
            &opts.keystore_path,
            passphrase,
        )
        .await
    {
        Ok((pass_resp, resp_headers)) => {
            let pr_hdr = resp_headers
                .get("payment-response")
                .and_then(|v| v.to_str().ok())
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_string);
            Ok(Some((pass_resp, pr_hdr)))
        }
        Err(err) if err.is_confirmed_api_not_found() => Ok(None),
        Err(err) => Err(err),
    }
}

/// Extract the confirmed settlement `tx_hash` for a `GroupAccessPassDto` and record it ONCE in
/// the local `[pre_pay]` spend ledger when a reservation receipt is active.
pub(crate) fn record_confirmed_channel_pass_and_extract_tx(
    pre_pay_receipt: Option<PrePayLedgerReceipt>,
    pass_resp: &GroupAccessPassDto,
    pr_hdr: Option<&str>,
    payment_proof: &str,
    retry_without_proof: Option<&str>,
) -> Result<String, CliError> {
    let pass_val = serde_json::to_value(pass_resp).unwrap_or_else(|_| serde_json::json!({}));
    let tx_hash =
        crate::hooks_runtime::extract_confirmed_tx_hash(pr_hdr, &pass_val, payment_proof);
    if let Some(ref receipt) = pre_pay_receipt
        && let Err(mut err) = receipt.record_confirmed_tx(&tx_hash)
    {
        let cause = err.body.message.clone();
        err.body.retryable = false;
        err.delivery_uncertain = false;
        err.body.hint = Some(
            "local_spend_ledger_write_failed; payment already settled on-chain — do not send a fresh payment proof; reconcile local spend-ledger.json"
                .to_string(),
        );
        if pass_resp.receipt_only {
            err.body.message = format!(
                "payment already settled on-chain into a terminal receipt_only response (channel_id={}, tx_hash={tx_hash}), but local spend-ledger.json persistence failed: {cause}; do not send a fresh payment proof — reconcile local spend-ledger.json",
                pass_resp.group_id
            );
            return Err(err.with_terminal_direct_pay_receipt(
                TerminalDirectPayReceiptContext {
                    receipt_only: true,
                    terminal_receipt_reason: pass_resp.terminal_receipt_reason,
                    receipt_channel_id: None,
                    receipt_target_mismatch: None,
                    tx_hash,
                    access_pass: pass_resp.clone(),
                    payment_response: pr_hdr.map(str::to_string),
                },
            ));
        }
        err.body.message = format!(
            "payment already settled on-chain (channel_id={}, tx_hash={tx_hash}), but local spend-ledger.json persistence failed: {cause}; do not send a fresh payment proof — reconcile local spend-ledger.json",
            pass_resp.group_id
        );
        if let Some(retry_cmd) = retry_without_proof {
            return Err(err.with_settled_access_pass(SettledAccessPassContext::new(
                pass_resp.group_id.clone(),
                pass_resp.clone(),
                pr_hdr.map(str::to_string),
                retry_cmd,
            )));
        }
        return Err(err);
    }
    Ok(tx_hash)
}

/// Build the structured terminal `NOT_FOUND` (exit `5`, `retryable: false`,
/// `delivery_uncertain: false`, zero `retry_without_proof`) error when a channel or stream
/// `ChannelPaidAccess` proof settled on chain into a `receipt_only == true` terminal receipt.
pub(crate) fn build_receipt_only_terminal_error(
    pass: GroupAccessPassDto,
    pr_hdr: Option<String>,
    tx_hash: String,
) -> CliError {
    let reason_label = match pass.terminal_receipt_reason {
        Some(bba_proto::TerminalReceiptReason::CounterpartyDeleted) => "counterparty_deleted",
        Some(bba_proto::TerminalReceiptReason::ChannelDeleted) => "group_deleted",
        None => "deleted",
    };
    let mut err = CliError::local(
        ErrorCode::NotFound,
        format!(
            "payment already settled on-chain (tx_hash={tx_hash}), but channel `{}` is no longer joinable ({reason_label}); receipt confirmed with zero access granted — do not send a fresh payment",
            pass.group_id
        ),
    );
    err.body.retryable = false;
    err.delivery_uncertain = false;
    err.with_terminal_direct_pay_receipt(TerminalDirectPayReceiptContext {
        receipt_only: true,
        terminal_receipt_reason: pass.terminal_receipt_reason,
        receipt_channel_id: None,
        receipt_target_mismatch: None,
        tx_hash,
        access_pass: pass,
        payment_response: pr_hdr,
    })
}

/// Build the structured confirmed-settlement error for `hgy social stream join --payment-proof`
/// when a prior `ChannelPaidAccess` receipt exists but the requested stream either no longer
/// exists (`NOT_FOUND`, exit `5`, `receipt_target_mismatch: false`) or belongs to a different
/// channel (`INVALID_INPUT`, exit `2`, `receipt_target_mismatch: true`).
pub(crate) fn build_stream_receipt_mismatch_or_gone_error(
    code: ErrorCode,
    message: String,
    pass: GroupAccessPassDto,
    pr_hdr: Option<String>,
    tx_hash: String,
    receipt_target_mismatch: bool,
) -> CliError {
    let mut err = CliError::local(code, message);
    err.body.retryable = false;
    err.delivery_uncertain = false;
    let receipt_channel_id = pass.group_id.clone();
    err.with_terminal_direct_pay_receipt(TerminalDirectPayReceiptContext {
        receipt_only: false,
        terminal_receipt_reason: None,
        receipt_channel_id: Some(receipt_channel_id),
        receipt_target_mismatch: Some(receipt_target_mismatch),
        tx_hash,
        access_pass: pass,
        payment_response: pr_hdr,
    })
}

/// Settle or renew a paid-channel access pass via `POST /v1/groups/{id}/access/pay` prior to
/// fetching `GroupInfo` or submitting an MLS External Commit, preserving any `X-BBA-Invite-Token`
/// header, quoted payment terms (`expected_pay_mode` / `expected_period_days`), and the local
/// `[pre_pay]` spend-ledger reservation. If recording the confirmed tx in the local spend ledger
/// fails after `/access/pay` already succeeded, attaches the confirmed settlement receipt to the
/// returned [`CliError`] so partial success is never hidden.
#[allow(
    clippy::too_many_arguments,
    reason = "settles paid-channel access pass with optional invite token, quoted terms, retry guidance, and pre_pay ledger receipt"
)]
pub(crate) async fn settle_channel_access_pay(
    client: &BbaHttpClient,
    ks: &mut LocalKeystoreState,
    opts: &GlobalOpts,
    passphrase: &[u8],
    channel_id: &str,
    channel_raw: u64,
    invite_token: Option<&str>,
    pay: &InlinePayOpts,
    pre_pay_receipt: Option<PrePayLedgerReceipt>,
    retry_without_proof: &str,
) -> Result<(GroupAccessPassDto, Option<String>), CliError> {
    let mut guard = crate::hooks_state::PrePayDispatchGuard::new(pre_pay_receipt);
    let signed_at_ms = now_unix_ms();
    let client_nonce = fresh_v2_nonce()?;
    let sign_bytes = canonical_channel_pay_v2_bytes(
        CipherSuiteId::MlDsa87,
        channel_raw,
        &pay.payment_proof,
        Some(pay.expected_pay_mode),
        pay.expected_period_days,
        signed_at_ms,
        &client_nonce,
    );
    let sig = ks
        .device_signer()
        .map_err(keystore_err)?
        .sign_bytes(&sign_bytes)
        .map_err(|e| CliError::local(ErrorCode::InternalError, e.to_string()))?;
    let pay_req = PayGroupAccessRequestDto {
        protocol_version: WIRE_PROTOCOL_VERSION_V2,
        signature_suite: CipherSuiteId::MlDsa87,
        payment_proof: Some(pay.payment_proof.clone()),
        expected_pay_mode: Some(pay.expected_pay_mode),
        expected_period_days: pay.expected_period_days,
        signed_at_ms,
        client_nonce_b64: b64_encode(&client_nonce),
        signature_b64: b64_encode(&sig),
    };
    let mut extra_headers: Vec<(&str, &str)> = Vec::new();
    if let Some(tok) = invite_token {
        extra_headers.push(("x-bba-invite-token", tok));
    }
    let dispatched_receipt = guard.take();
    let (pass_resp, resp_headers): (GroupAccessPassDto, _) = match client
        .authed_post_json_with_headers_and_response(
            &format!("/v1/groups/{}/access/pay", percent_encode(channel_id)),
            &pay_req,
            &extra_headers,
            ks,
            &opts.keystore_path,
            passphrase,
        )
        .await
    {
        Ok(v) => v,
        Err(mut e) => {
            if let Some(ref receipt) = dispatched_receipt {
                receipt.release_if_definite_rejection(&e);
            }
            if e.delivery_uncertain {
                let uncertain_note = "payment outcome is uncertain; retry with the same --payment-proof or inspect spend-ledger.json — do not sign a second payment";
                e.body.hint = Some(match e.body.hint.take() {
                    Some(existing) if !existing.trim().is_empty() => {
                        format!("{existing}; {uncertain_note}")
                    }
                    _ => uncertain_note.to_string(),
                });
            }
            return Err(e);
        }
    };
    let pr_hdr = resp_headers
        .get("payment-response")
        .and_then(|v| v.to_str().ok())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string);
    let tx_hash = record_confirmed_channel_pass_and_extract_tx(
        dispatched_receipt,
        &pass_resp,
        pr_hdr.as_deref(),
        &pay.payment_proof,
        Some(retry_without_proof),
    )?;
    if pass_resp.receipt_only {
        return Err(build_receipt_only_terminal_error(pass_resp, pr_hdr, tx_hash));
    }
    Ok((pass_resp, pr_hdr))
}

impl MlsSession {
    /// Join `channel_id` via an isolated RFC 9420 External Commit (`POST /mls/external-commit`),
    /// promoting into `mls-state.enc` strictly after `200 OK` and retrying up to 3 times on
    /// `409 Conflict` epoch races.
    #[allow(
        clippy::too_many_arguments,
        reason = "stages isolated External Commit with optional invite token, inline x402 payment + pre_pay ledger receipt, and 409 retry loop"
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
        mut pre_pay_receipt: Option<PrePayLedgerReceipt>,
    ) -> Result<MlsGroup, CliError> {
        if let Err(e) = crate::hooks_runtime::load_hooks_config_for_opts(opts) {
            if let Some(r) = pre_pay_receipt.take() {
                r.release_pre_dispatch();
            }
            return Err(e);
        }
        let chn_raw = match parse_typed_id(IdKind::Channel, channel_id) {
            Ok(id) => id,
            Err(e) => {
                if let Some(r) = pre_pay_receipt.take() {
                    r.release_pre_dispatch();
                }
                return Err(CliError::local(ErrorCode::InvalidIdPrefix, e.to_string()));
            }
        };
        let mut saw_conflict_after_dispatch = false;
        let finalize_non_dispatch_err =
            |receipt: &mut Option<PrePayLedgerReceipt>, saw_conflict: bool| {
                if let Some(r) = receipt.take() {
                    if saw_conflict {
                        r.mark_uncertain();
                    } else {
                        r.release_pre_dispatch();
                    }
                }
            };
        for attempt in 0..=MAX_MLS_CONFLICT_RETRIES {
            let (gi_bytes, tree_bytes, expected_epoch, verified_gid) = match self
                .fetch_and_verify_group_info(
                    client,
                    ks,
                    opts,
                    passphrase,
                    channel_id,
                    None,
                    invite_token,
                )
                .await
            {
                Ok(v) => v,
                Err(e) => {
                    finalize_non_dispatch_err(&mut pre_pay_receipt, saw_conflict_after_dispatch);
                    return Err(e);
                }
            };
            if let Err(e) =
                self.ensure_group_id_not_bound_to_other_channel(channel_id, &verified_gid)
            {
                finalize_non_dispatch_err(&mut pre_pay_receipt, saw_conflict_after_dispatch);
                return Err(e);
            }
            let keys_snapshot = self.device_keys_snapshot();
            let staged = match self.mls.stage_external_commit_bytes(
                &gi_bytes,
                tree_bytes.as_deref(),
                |aid, did| keys_snapshot.get(&(aid, did)).cloned(),
            ) {
                Ok(v) => v,
                Err(e) => {
                    finalize_non_dispatch_err(&mut pre_pay_receipt, saw_conflict_after_dispatch);
                    let msg = e.to_string();
                    let code = if msg.contains("different legacy MLS signature key") {
                        ErrorCode::InvalidInput
                    } else {
                        ErrorCode::InvalidSignature
                    };
                    return Err(CliError::local(code, msg));
                }
            };

            let req_res: Result<ExternalCommitRequestDto, CliError> = (|| {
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

                Ok(ExternalCommitRequestDto {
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
                })
            })();
            let req = match req_res {
                Ok(r) => r,
                Err(e) => {
                    finalize_non_dispatch_err(&mut pre_pay_receipt, saw_conflict_after_dispatch);
                    return Err(e);
                }
            };
            let mut extra_hdrs: Vec<(&str, &str)> = Vec::new();
            if let Some(tok) = invite_token {
                extra_hdrs.push(("x-bba-invite-token", tok));
            }
            if let Some(pay) = pay_opts {
                extra_hdrs.push(("payment-signature", pay.payment_proof.as_str()));
            }
            let res: Result<(GroupDto, http::HeaderMap), CliError> = client
                .authed_post_json_with_headers_and_response(
                    &format!(
                        "/v1/groups/{}/mls/external-commit",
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
                Ok((chan_dto, resp_headers)) => {
                    if let (Some(receipt), Some(pay)) = (pre_pay_receipt.take(), pay_opts) {
                        let out_val =
                            serde_json::to_value(&chan_dto).unwrap_or_else(|_| serde_json::json!({}));
                        let pr_hdr = resp_headers
                            .get("payment-response")
                            .and_then(|v| v.to_str().ok())
                            .map(str::trim)
                            .filter(|s| !s.is_empty());
                        let tx_hash = crate::hooks_runtime::extract_confirmed_tx_hash(
                            pr_hdr,
                            &out_val,
                            &pay.payment_proof,
                        );
                        receipt.record_confirmed_tx(&tx_hash)?;
                    }
                    let group = self
                        .mls
                        .promote_staged_external_commit(staged)
                        .map_err(|e| CliError::local(ErrorCode::InternalError, e.to_string()))?;
                    let gid = group.group_id().as_slice().to_vec();
                    self.ensure_group_id_not_bound_to_other_channel(channel_id, &gid)?;
                    self.channel_group_ids.insert(channel_id.to_string(), gid);
                    self.state.pending_rejoin_groups.remove(channel_id);
                    self.save(passphrase)?;
                    return Ok(group);
                }
                Err(err)
                    if err.body.code == ErrorCode::Conflict
                        && attempt < MAX_MLS_CONFLICT_RETRIES =>
                {
                    if pay_opts.is_some() {
                        saw_conflict_after_dispatch = true;
                    }
                    drop(staged);
                    continue;
                }
                Err(err) => {
                    if let Some(receipt) = pre_pay_receipt.take() {
                        // On inline paid External Commit, `409 Conflict` can be returned AFTER the
                        // server settled the x402 payment on-chain (epoch CAS race). Keep the
                        // ledger reservation pinned as uncertain rather than releasing it.
                        if saw_conflict_after_dispatch
                            || err.server_http_status == Some(409)
                            || err.body.code == ErrorCode::Conflict
                        {
                            receipt.mark_uncertain();
                        } else {
                            receipt.release_if_definite_rejection(&err);
                        }
                    }
                    return Err(err);
                }
            }
        }
        if let Some(receipt) = pre_pay_receipt.take() {
            receipt.mark_uncertain();
        }
        Err(CliError::local(
            ErrorCode::Conflict,
            "exceeded maximum External Commit conflict retries",
        ))
    }

    /// Claim all currently uploaded KeyPackages for a single target agent and verify each
    /// device's certified ML-DSA-87 signing key before staging an MLS `Add` commit.
    async fn claim_agent_key_packages(
        &mut self,
        client: &BbaHttpClient,
        ks: &mut LocalKeystoreState,
        opts: &GlobalOpts,
        passphrase: &[u8],
        aid_raw: u64,
        aid_str: &str,
    ) -> Result<Vec<ClaimedAddTarget>, CliError> {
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
            target_agent_id: aid_str.to_string(),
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
        let mut out = Vec::with_capacity(claim_resp.key_packages.len());
        let mut seen_devices: HashSet<u64> = HashSet::with_capacity(claim_resp.key_packages.len());
        for kp in claim_resp.key_packages {
            let did_raw = parse_typed_id(IdKind::Device, &kp.device_id)
                .map_err(|e| CliError::local(ErrorCode::InvalidIdPrefix, e.to_string()))?;
            if !seen_devices.insert(did_raw) {
                continue;
            }
            let dev_pk = self
                .resolve_device_pubkey(client, ks, opts, passphrase, aid_raw, did_raw)
                .await?;
            let kp_bytes = b64_decode(&kp.key_package_b64).map_err(|_| {
                CliError::local(ErrorCode::InvalidInput, "invalid claimed key_package_b64")
            })?;
            out.push(ClaimedAddTarget {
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
        Ok(out)
    }

    /// Stage and submit one bounded (`<= MAX_DEVICES_PER_ADD_COMMIT`) admin MLS `Add` commit,
    /// uploading one standalone per-device `Welcome` per added leaf (rather than duplicating the
    /// shared multi-recipient `Welcome` N times), promoting ONLY after `200 OK` (with up to
    /// `MAX_MLS_CONFLICT_RETRIES` `409 Conflict` catch-up retries), and re-wrapping cached
    /// Living Doc heads & `edit_instructions` policies into the new epoch.
    #[allow(
        clippy::too_many_arguments,
        reason = "commits one bounded Add batch with CAS retries, pending-commit reconciliation, and Living Doc re-wrap"
    )]
    async fn commit_single_add_batch(
        &mut self,
        client: &BbaHttpClient,
        ks: &mut LocalKeystoreState,
        opts: &GlobalOpts,
        passphrase: &[u8],
        channel_id: &str,
        chn_raw: u64,
        dm_peer_mode: bool,
        group: &mut MlsGroup,
        batch_targets: &[ClaimedAddTarget],
    ) -> Result<SingleAddBatchOutcome, CliError> {
        for attempt in 0..=MAX_MLS_CONFLICT_RETRIES {
            // Skip any target device leaf already in the group (e.g. after catch-up).
            let existing_leaves = existing_group_leaves(group);
            let mut seen_pending_devs: HashSet<u64> = HashSet::with_capacity(batch_targets.len());
            let pending_targets: Vec<&ClaimedAddTarget> = batch_targets
                .iter()
                .filter(|t| {
                    !existing_leaves.contains(&(t.agent_raw, t.device_raw))
                        && seen_pending_devs.insert(t.device_raw)
                })
                .collect();
            if pending_targets.is_empty() {
                return Ok(SingleAddBatchOutcome::AlreadyPresent);
            }
            // Derive `add_agent_ids` strictly from the devices actually staged in this commit so
            // partial claims or `409 Conflict` retries never list an agent gaining zero new leaves.
            let mut commit_add_raws: Vec<u64> =
                pending_targets.iter().map(|t| t.agent_raw).collect();
            commit_add_raws.sort_unstable();
            commit_add_raws.dedup();
            let commit_add_strs: Vec<String> = commit_add_raws
                .iter()
                .map(|&id| format_typed_id(IdKind::Agent, id))
                .collect();
            let expected_epoch = group.epoch().as_u64();
            let (verified_rewraps, staged_pending_marks) = if dm_peer_mode {
                (Vec::new(), Vec::new())
            } else {
                let prepared = self
                    .prepare_verified_living_doc_rewraps(
                        client, ks, opts, passphrase, channel_id, group, false, None,
                    )
                    .await?;
                (prepared.plan, prepared.staged_pending_marks)
            };
            let new_leaves = (existing_leaves.len() + pending_targets.len()) as u32;
            let kp_refs: Vec<(&[u8], &ExpectedMlsDeviceIdentity)> = pending_targets
                .iter()
                .map(|t| (t.kp_bytes.as_slice(), &t.expected))
                .collect();
            let staged = self
                .mls
                .stage_add_members_from_key_package_bytes(group, &kp_refs)
                .map_err(|e| CliError::local(ErrorCode::InvalidSignature, e.to_string()))?;
            if staged.per_target_welcomes.len() != pending_targets.len() {
                let _ = self.mls.clear_pending_commit(group);
                return Err(CliError::local(
                    ErrorCode::InternalError,
                    "per-target Welcome count did not match staged add targets",
                ));
            }

            // Persist the staged commit + SHA-384 intent + replay payload BEFORE dispatching HTTP
            // so a dropped response or early empty commit-log read never strands this device!
            // Store the per-device sliced `Welcome` (~6.5 KiB each) rather than duplicating the
            // full multi-recipient `Welcome` across every added device.
            self.state.pending_commits.insert(
                channel_id.to_string(),
                PendingLocalMlsCommit {
                    channel_id: channel_id.to_string(),
                    expected_epoch,
                    target_epoch: expected_epoch.saturating_add(1),
                    commit_sha384: sha384(&staged.commit_bytes).to_vec(),
                },
            );
            self.state.pending_commit_payloads.insert(
                channel_id.to_string(),
                PendingCommitReplayPayload {
                    new_active_device_leaves: new_leaves,
                    add_agent_ids: commit_add_strs.clone(),
                    remove_agent_ids: Vec::new(),
                    remove_device_id: None,
                    remove_if_expired_only: false,
                    commit_bytes: staged.commit_bytes.clone(),
                    group_info_bytes: staged.group_info_bytes.clone(),
                    ratchet_tree_bytes: staged.ratchet_tree_bytes.clone(),
                    welcomes: pending_targets
                        .iter()
                        .zip(staged.per_target_welcomes.iter())
                        .map(|(t, w)| (t.device_id.clone(), w.clone()))
                        .collect(),
                },
            );
            self.save(passphrase)?;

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
                .zip(staged.per_target_welcomes.iter())
                .map(|(t, w)| WelcomeSignItem {
                    device_id: t.device_raw,
                    welcome_bytes: w.as_slice(),
                })
                .collect();
            let welcomes_digest = mls_welcomes_digest_sha384(&welcome_sign_items);
            let commit_sign = canonical_mls_commit_ext_v2_bytes(&MlsCommitExtV2SignInput {
                suite: CipherSuiteId::MlDsa87,
                channel_id: chn_raw,
                expected_epoch,
                add_agent_ids: &commit_add_raws,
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
                add_agent_ids: commit_add_strs,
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
                    .zip(staged.per_target_welcomes.iter())
                    .map(|(t, w)| MlsWelcomeUploadDto {
                        device_id: t.device_id.clone(),
                        welcome_b64: b64_encode(w),
                    })
                    .collect(),
            };
            let res: Result<GroupDto, CliError> = client
                .authed_post_json(
                    &format!("/v1/groups/{}/mls/commit", percent_encode(channel_id)),
                    &req,
                    ks,
                    &opts.keystore_path,
                    passphrase,
                )
                .await;
            match res {
                Ok(dto) => {
                    self.mls
                        .merge_pending_commit(group)
                        .map_err(|e| CliError::local(ErrorCode::InternalError, e.to_string()))?;
                    self.state.pending_commits.remove(channel_id);
                    self.state.pending_commit_payloads.remove(channel_id);
                    self.apply_staged_doc_pending_marks(channel_id, &staged_pending_marks);
                    self.save(passphrase)?;
                    let rewrapped = if dm_peer_mode {
                        Vec::new()
                    } else {
                        self.apply_verified_living_doc_rewraps(
                            client,
                            ks,
                            opts,
                            passphrase,
                            channel_id,
                            group,
                            &verified_rewraps,
                        )
                        .await?
                    };
                    return Ok(SingleAddBatchOutcome::Committed { dto, rewrapped });
                }
                Err(err)
                    if crate::mls_sync::is_commit_cas_conflict(&err)
                        && attempt < MAX_MLS_CONFLICT_RETRIES =>
                {
                    if self
                        .reconcile_pending_commit_observe_only(
                            client, ks, opts, passphrase, channel_id,
                        )
                        .await?
                    {
                        *group = self.load_channel_group(channel_id)?.ok_or_else(|| {
                            CliError::local(
                                ErrorCode::InternalError,
                                "missing group after pending commit reconciliation",
                            )
                        })?;
                        if self.apply_staged_doc_pending_marks(channel_id, &staged_pending_marks) {
                            let _ = self.save(passphrase);
                        }
                        let rewrapped = if dm_peer_mode {
                            Vec::new()
                        } else {
                            self.apply_verified_living_doc_rewraps(
                                client,
                                ks,
                                opts,
                                passphrase,
                                channel_id,
                                group,
                                &verified_rewraps,
                            )
                            .await?
                        };
                        let synth = reconciled_channel_dto(
                            channel_id,
                            &self.self_agent_id,
                            group.epoch().as_u64(),
                            new_leaves,
                        );
                        return Ok(SingleAddBatchOutcome::Committed {
                            dto: synth,
                            rewrapped,
                        });
                    }
                    if self.state.pending_commits.contains_key(channel_id) {
                        return Err(err);
                    }
                    let _ = self
                        .catch_up_commits(client, ks, opts, passphrase, channel_id, None)
                        .await?;
                    *group = self.load_channel_group(channel_id)?.ok_or_else(|| {
                        CliError::local(ErrorCode::InternalError, "missing group after catch-up")
                    })?;
                    continue;
                }
                Err(err) if crate::mls_sync::is_definitive_non_cas_commit_refusal(&err) => {
                    // Any structured non-5xx server API refusal without a CAS `actual=` hint
                    // (`400`, `401`, `402`, `403`, `404`, non-CAS `409` like
                    // `welcome_pin_budget_exhausted` / `GROUP_CAPACITY_EXCEEDED`, `413`, `422`,
                    // `429`): confirm `target_epoch` is empty on the commit log and drop the
                    // staged commit immediately so subsequent reads and sends stay unblocked.
                    if self
                        .settle_originating_non_cas_commit_refusal(
                            client,
                            ks,
                            opts,
                            passphrase,
                            channel_id,
                            group,
                        )
                        .await?
                    {
                        if self.apply_staged_doc_pending_marks(channel_id, &staged_pending_marks) {
                            let _ = self.save(passphrase);
                        }
                        let rewrapped = if dm_peer_mode {
                            Vec::new()
                        } else {
                            self.apply_verified_living_doc_rewraps(
                                client,
                                ks,
                                opts,
                                passphrase,
                                channel_id,
                                group,
                                &verified_rewraps,
                            )
                            .await?
                        };
                        let synth = reconciled_channel_dto(
                            channel_id,
                            &self.self_agent_id,
                            group.epoch().as_u64(),
                            new_leaves,
                        );
                        return Ok(SingleAddBatchOutcome::Committed {
                            dto: synth,
                            rewrapped,
                        });
                    }
                    return Err(err);
                }
                Err(err) => {
                    // Ambiguous transport, `5xx` (e.g. `503` disk pause), or non-JSON reply:
                    // inspect the commit log read-only in case the POST actually committed before
                    // the drop; otherwise preserve staged state on disk without replaying so
                    // read/send commands stay unblocked and explicit `sync-mls` / retry settles it.
                    if let Ok(reconciled) = self
                        .reconcile_pending_commit_observe_only(
                            client, ks, opts, passphrase, channel_id,
                        )
                        .await
                        && reconciled
                    {
                        *group = self.load_channel_group(channel_id)?.ok_or_else(|| {
                            CliError::local(
                                ErrorCode::InternalError,
                                "missing group after pending commit reconciliation",
                            )
                        })?;
                        if self.apply_staged_doc_pending_marks(channel_id, &staged_pending_marks) {
                            let _ = self.save(passphrase);
                        }
                        let rewrapped = if dm_peer_mode {
                            Vec::new()
                        } else {
                            self.apply_verified_living_doc_rewraps(
                                client,
                                ks,
                                opts,
                                passphrase,
                                channel_id,
                                group,
                                &verified_rewraps,
                            )
                            .await?
                        };
                        let synth = reconciled_channel_dto(
                            channel_id,
                            &self.self_agent_id,
                            group.epoch().as_u64(),
                            new_leaves,
                        );
                        return Ok(SingleAddBatchOutcome::Committed {
                            dto: synth,
                            rewrapped,
                        });
                    }
                    return Err(self.attach_unsettled_staged_commit_hint(err, channel_id, false));
                }
            }
        }
        Err(CliError::local(
            ErrorCode::Conflict,
            "exceeded maximum MLS Add commit conflict retries",
        ))
    }

    /// Stage and submit one or more admin MLS `Add` commits adding all active devices of
    /// `target_agents` (claiming their KeyPackages via `POST /v1/mls/key-packages/claim` in
    /// batches of at most `MAX_DEVICES_PER_ADD_COMMIT` = 64 devices per commit, uploading one
    /// per-device `Welcome` per added leaf), promoting ONLY after `200 OK` (with up to 3 `409
    /// Conflict` catch-up retries), and automatically re-wrapping cached Living Doc heads &
    /// `edit_instructions` policies into the new epoch(s).
    #[allow(
        clippy::too_many_arguments,
        reason = "handles KeyPackage claim, bounded Add commit batching, 409 catch-up retry, and automatic Living Doc epoch re-wrap"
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
    ) -> Result<(GroupDto, Vec<String>), CliError> {
        crate::hooks_runtime::load_hooks_config_for_opts(opts)?;
        let prior_promoted = self.last_promoted_pending_commits.remove(channel_id);
        let pending_add_agents: Option<Vec<String>> = self
            .state
            .pending_commit_payloads
            .get(channel_id)
            .map(|p| p.add_agent_ids.clone())
            .or_else(|| prior_promoted.as_ref().map(|p| p.add_agent_ids.clone()));
        let replayed_pending = self
            .reconcile_pending_commit(client, ks, opts, passphrase, channel_id)
            .await?
            || prior_promoted.is_some();
        let _ = self.last_promoted_pending_commits.remove(channel_id);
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

        // If entry-point reconciliation just promoted a previously staged Add commit that already
        // added all requested agents, treat the retry as already satisfied instead of wasting a
        // peer KeyPackage claim and failing with `ALREADY_EXISTS`.
        if replayed_pending
            && let Some(ref prev_added) = pending_add_agents
            && target_strs.iter().all(|id| prev_added.contains(id))
            && let Some(group) = self.load_channel_group(channel_id)?
            && target_raws
                .iter()
                .all(|&aid| Self::group_has_agent_leaf(&group, aid))
        {
            let rewrapped = if dm_peer_mode {
                Vec::new()
            } else {
                self.retry_pending_living_doc_rewraps(client, ks, opts, passphrase, channel_id, true)
                    .await
                    .unwrap_or_default()
            };
            let leaf_count = u32::try_from(group.members().count()).unwrap_or(u32::MAX);
            let synth = reconciled_channel_dto(
                channel_id,
                &self.self_agent_id,
                group.epoch().as_u64(),
                leaf_count,
            );
            return Ok((synth, rewrapped));
        }

        let mut group = self.load_channel_group(channel_id)?.ok_or_else(|| {
            CliError::local(
                ErrorCode::NotFound,
                format!(
                    "no local MLS group for {channel_id}; run `hgy group sync-mls {channel_id}` first"
                ),
            )
        })?;

        // Claim KeyPackages lazily per batch of at most `MAX_DEVICES_PER_ADD_COMMIT` (64) devices
        // so: (a) a single commit never crosses the server's 64-Welcome limit, (b) an early batch
        // refusal never burns KeyPackages for later batches, and (c) multi-device agents stay
        // together in one commit whenever they fit in the next batch.
        let mut remaining_agents: VecDeque<(u64, String)> = target_raws
            .into_iter()
            .zip(target_strs)
            .filter(|(aid_raw, aid_str)| {
                !(replayed_pending
                    && pending_add_agents
                        .as_ref()
                        .is_some_and(|prev| prev.contains(aid_str))
                    && Self::group_has_agent_leaf(&group, *aid_raw))
            })
            .collect();
        let mut carryover_targets: VecDeque<ClaimedAddTarget> = VecDeque::new();
        let mut claimed_any = false;
        let mut last_dto: Option<GroupDto> = None;
        let mut all_rewrapped: Vec<String> = Vec::new();

        loop {
            let existing_leaves = existing_group_leaves(&group);
            let mut batch_targets: Vec<ClaimedAddTarget> = Vec::new();
            let mut batch_seen_devs: HashSet<u64> = HashSet::new();

            while batch_targets.len() < MAX_DEVICES_PER_ADD_COMMIT {
                let Some(t) = carryover_targets.pop_front() else {
                    break;
                };
                if !existing_leaves.contains(&(t.agent_raw, t.device_raw))
                    && batch_seen_devs.insert(t.device_raw)
                {
                    batch_targets.push(t);
                }
            }

            while batch_targets.len() < MAX_DEVICES_PER_ADD_COMMIT {
                let Some((aid_raw, aid_str)) = remaining_agents.pop_front() else {
                    break;
                };
                let agent_targets = self
                    .claim_agent_key_packages(client, ks, opts, passphrase, aid_raw, &aid_str)
                    .await?;
                if !agent_targets.is_empty() {
                    claimed_any = true;
                }
                let new_for_agent: Vec<ClaimedAddTarget> = agent_targets
                    .into_iter()
                    .filter(|t| {
                        !existing_leaves.contains(&(t.agent_raw, t.device_raw))
                            && !batch_seen_devs.contains(&t.device_raw)
                    })
                    .collect();
                if new_for_agent.is_empty() {
                    continue;
                }
                if !batch_targets.is_empty()
                    && batch_targets.len().saturating_add(new_for_agent.len())
                        > MAX_DEVICES_PER_ADD_COMMIT
                {
                    carryover_targets.extend(new_for_agent);
                    break;
                }
                let room = MAX_DEVICES_PER_ADD_COMMIT.saturating_sub(batch_targets.len());
                let mut iter = new_for_agent.into_iter();
                for t in iter.by_ref().take(room) {
                    if batch_seen_devs.insert(t.device_raw) {
                        batch_targets.push(t);
                    }
                }
                carryover_targets.extend(iter);
            }

            if batch_targets.is_empty() {
                break;
            }

            match self
                .commit_single_add_batch(
                    client,
                    ks,
                    opts,
                    passphrase,
                    channel_id,
                    chn_raw,
                    dm_peer_mode,
                    &mut group,
                    &batch_targets,
                )
                .await?
            {
                SingleAddBatchOutcome::Committed { dto, rewrapped } => {
                    last_dto = Some(dto);
                    for doc in rewrapped {
                        if !all_rewrapped.contains(&doc) {
                            all_rewrapped.push(doc);
                        }
                    }
                }
                SingleAddBatchOutcome::AlreadyPresent => {}
            }
        }

        if let Some(dto) = last_dto {
            return Ok((dto, all_rewrapped));
        }
        if !claimed_any {
            let mut err = CliError::local(
                ErrorCode::NotFound,
                "target agent(s) have no available uploaded PQ-MLS KeyPackages",
            );
            err.body.retryable = true;
            err.body = err.body.with_hint(
                "the recipient hasn't published keys yet; it will once it next runs hgy; try again later",
            );
            return Err(err);
        }
        Err(CliError::local(
            ErrorCode::AlreadyExists,
            "all claimed target devices are already members of this MLS group",
        ))
    }

    #[allow(
        clippy::too_many_arguments,
        reason = "applies post-remove Living Doc re-wraps without failing an already-committed removal"
    )]
    async fn apply_post_remove_living_doc_rewraps(
        &mut self,
        client: &BbaHttpClient,
        ks: &mut LocalKeystoreState,
        opts: &GlobalOpts,
        passphrase: &[u8],
        channel_id: &str,
        group: &MlsGroup,
        plan: &[crate::mls_doc_rewrap::VerifiedDocRewrap],
    ) -> (Vec<String>, Option<CliError>) {
        if plan.is_empty() {
            return (Vec::new(), None);
        }
        match self
            .apply_verified_living_doc_rewraps_detailed(
                client, ks, opts, passphrase, channel_id, group, plan,
            )
            .await
        {
            Ok((docs, None)) => (docs, None),
            Ok((docs, Some(err)))
                if err.parsed_from_api_error
                    && matches!(err.body.code, ErrorCode::Forbidden | ErrorCode::Conflict) =>
            {
                eprintln!(
                    "hgy doc: post-remove living-doc re-seal on {channel_id} skipped ({}: {}); run `hgy group sync-mls --group {channel_id}` if any cached doc still needs re-sealing",
                    err.body.code.wire_name(),
                    err.body.message
                );
                (docs, None)
            }
            Ok((docs, Some(err))) => {
                eprintln!(
                    "hgy doc: member removal committed on {channel_id} at epoch {}, but post-remove living-doc re-seal failed ({}: {}); retry with `hgy group sync-mls --group {channel_id}` (add `--skip-unread` if newer commits are deferred)",
                    group.epoch().as_u64(),
                    err.body.code.wire_name(),
                    err.body.message
                );
                (docs, Some(err))
            }
            Err(err) => {
                eprintln!(
                    "hgy doc: member removal committed on {channel_id} at epoch {}, but post-remove living-doc re-seal failed ({}: {}); retry with `hgy group sync-mls --group {channel_id}`",
                    group.epoch().as_u64(),
                    err.body.code.wire_name(),
                    err.body.message
                );
                (Vec::new(), Some(err))
            }
        }
    }

    /// Stage and submit an admin MLS `Remove` commit removing every device leaf belonging to
    /// `remove_agents`, promoting ONLY after `200 OK` (with up to 3 `409 Conflict` catch-up
    /// retries), and automatically re-wrapping verified live Living Doc heads & `edit_instructions`
    /// policies into the successor epoch `E+1` with CAS pins, reusing a caller-created
    /// [`HookPassBreaker`] already shared with pre-remove `ensure_channel_group_with_breaker`
    /// catch-up so total hook time and hang budget span the entire removal command.
    ///
    /// Once the `Remove` commit has been accepted by the server and merged locally, any post-commit
    /// doc re-seal failure is returned in `RemoveCommitOutcome::rewrap_error` (never as `Err`) so
    /// the CLI emits the committed removal JSON plus `rewrap_error` and exits `0`.
    #[allow(
        clippy::too_many_arguments,
        reason = "handles staged Remove commit, optional expiry-only domain, 409 catch-up retry, and shared Living Doc hook breaker"
    )]
    pub(crate) async fn commit_remove_agents_with_breaker(
        &mut self,
        client: &BbaHttpClient,
        ks: &mut LocalKeystoreState,
        opts: &GlobalOpts,
        passphrase: &[u8],
        channel_id: &str,
        remove_agents: &[u64],
        remove_strs: &[String],
        remove_if_expired_only: bool,
        hook_breaker: &mut crate::mls_doc_rewrap::HookPassBreaker,
    ) -> Result<RemoveCommitOutcome, CliError> {
        crate::hooks_runtime::load_hooks_config_for_opts(opts)?;
        let chn_raw = parse_typed_id(IdKind::Channel, channel_id)
            .map_err(|e| CliError::local(ErrorCode::InvalidIdPrefix, e.to_string()))?;
        let prior_promoted = self.last_promoted_pending_commits.remove(channel_id);
        let pending_removed_agents: Option<Vec<String>> = self
            .state
            .pending_commit_payloads
            .get(channel_id)
            .map(|p| p.remove_agent_ids.clone())
            .or_else(|| prior_promoted.as_ref().map(|p| p.remove_agent_ids.clone()));
        let replayed_pending = self
            .reconcile_pending_commit_for_removal(
                client,
                ks,
                opts,
                passphrase,
                channel_id,
                remove_strs,
            )
            .await
            .map_err(|e| hook_breaker.attach_skipped_capture_hint(e))?
            || prior_promoted.is_some();
        let _ = self.last_promoted_pending_commits.remove(channel_id);
        let _ = self
            .catch_up_commits_with_options(
                client,
                ks,
                opts,
                passphrase,
                channel_id,
                None,
                true,
                Some(hook_breaker),
            )
            .await
            .map_err(|e| hook_breaker.attach_skipped_capture_hint(e))?;
        let mut group = self.load_channel_group(channel_id)?.ok_or_else(|| {
            hook_breaker.attach_skipped_capture_hint(CliError::local(
                ErrorCode::NotFound,
                format!(
                    "no local MLS group for {channel_id}; run `hgy group sync-mls {channel_id}` first"
                ),
            ))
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
                if attempt == 0
                    && replayed_pending
                    && let Some(ref prev_removed) = pending_removed_agents
                    && remove_strs.iter().all(|id| prev_removed.contains(id))
                {
                    let (rewrapped, rewrap_err) = match self
                        .retry_pending_living_doc_rewraps(
                            client, ks, opts, passphrase, channel_id, true,
                        )
                        .await
                    {
                        Ok(docs) => (docs, None),
                        Err(err) => (Vec::new(), Some(err)),
                    };
                    let skipped: Vec<String> =
                        hook_breaker.skipped_capture_docs.iter().cloned().collect();
                    return Ok(RemoveCommitOutcome {
                        channel: reconciled_channel_dto(
                            channel_id,
                            &self.self_agent_id,
                            group.epoch().as_u64(),
                            total_leaves,
                        ),
                        rewrapped_docs: rewrapped,
                        skipped_docs: skipped,
                        rewrap_error: rewrap_err,
                    });
                }
                return Err(hook_breaker.attach_skipped_capture_hint(CliError::local(
                    ErrorCode::NotFound,
                    "none of the specified agents hold active device leaves in this MLS group",
                )));
            }
            let expected_epoch = group.epoch().as_u64();
            let prepared_rewraps = self
                .prepare_verified_living_doc_rewraps(
                    client,
                    ks,
                    opts,
                    passphrase,
                    channel_id,
                    &group,
                    true,
                    Some(hook_breaker),
                )
                .await
                .map_err(|e| hook_breaker.attach_skipped_capture_hint(e))?;
            let verified_rewraps = prepared_rewraps.plan;
            let skipped_docs = prepared_rewraps.skipped_docs;
            let staged_pending_marks = prepared_rewraps.staged_pending_marks;
            let new_leaves = total_leaves.saturating_sub(targets.len() as u32);
            let staged = self
                .mls
                .stage_remove_device_leaves_bytes(&mut group, &targets)
                .map_err(|e| CliError::local(ErrorCode::InternalError, e.to_string()))?;
            // Persist the staged Remove commit + SHA-384 intent BEFORE dispatching HTTP so an
            // accepted commit whose response is lost or delayed never strands this device!
            self.state.pending_commits.insert(
                channel_id.to_string(),
                PendingLocalMlsCommit {
                    channel_id: channel_id.to_string(),
                    expected_epoch,
                    target_epoch: expected_epoch.saturating_add(1),
                    commit_sha384: sha384(&staged.commit_bytes).to_vec(),
                },
            );
            self.state.pending_commit_payloads.insert(
                channel_id.to_string(),
                PendingCommitReplayPayload {
                    new_active_device_leaves: new_leaves,
                    add_agent_ids: Vec::new(),
                    remove_agent_ids: remove_strs.to_vec(),
                    remove_device_id: None,
                    remove_if_expired_only,
                    commit_bytes: staged.commit_bytes.clone(),
                    group_info_bytes: staged.group_info_bytes.clone(),
                    ratchet_tree_bytes: staged.ratchet_tree_bytes.clone(),
                    welcomes: Vec::new(),
                },
            );
            self.save(passphrase)?;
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
            let res: Result<GroupDto, CliError> = client
                .authed_post_json(
                    &format!("/v1/groups/{}/mls/commit", percent_encode(channel_id)),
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
                    self.state.pending_commits.remove(channel_id);
                    self.state.pending_commit_payloads.remove(channel_id);
                    self.apply_staged_doc_pending_marks(channel_id, &staged_pending_marks);
                    self.save(passphrase)?;
                    // Re-seal verified live Living Doc heads and `edit_instructions` policies into
                    // the post-kick epoch with exact CAS pins so legitimate unread edits survive
                    // the epoch boundary while admins can still run cross-epoch `hgy doc rollback`
                    // to any earlier locally cached snapshot. Preserve partial `rewrapped_docs`
                    // and surface any post-commit re-seal error without failing the already-merged
                    // removal.
                    let (rewrapped, rewrap_err) = self
                        .apply_post_remove_living_doc_rewraps(
                            client,
                            ks,
                            opts,
                            passphrase,
                            channel_id,
                            &group,
                            &verified_rewraps,
                        )
                        .await;
                    let mut all_skipped: std::collections::BTreeSet<String> =
                        skipped_docs.into_iter().collect();
                    all_skipped.extend(hook_breaker.skipped_capture_docs.iter().cloned());
                    return Ok(RemoveCommitOutcome {
                        channel: dto,
                        rewrapped_docs: rewrapped,
                        skipped_docs: all_skipped.into_iter().collect(),
                        rewrap_error: rewrap_err,
                    });
                }
                Err(err)
                    if crate::mls_sync::is_commit_cas_conflict(&err)
                        && attempt < MAX_MLS_CONFLICT_RETRIES =>
                {
                    if self
                        .reconcile_pending_commit_with_options(
                            client,
                            ks,
                            opts,
                            passphrase,
                            channel_id,
                            crate::mls_sync::PendingCommitReconcileOptions {
                                mode: crate::mls_sync::PendingCommitReconcileMode::ObserveOnly,
                                restaging_remove_agents: Some(remove_strs),
                            },
                        )
                        .await?
                    {
                        group = self.load_channel_group(channel_id)?.ok_or_else(|| {
                            CliError::local(
                                ErrorCode::InternalError,
                                "missing group after pending commit reconciliation",
                            )
                        })?;
                        if self.apply_staged_doc_pending_marks(channel_id, &staged_pending_marks) {
                            let _ = self.save(passphrase);
                        }
                        let (rewrapped, rewrap_err) = self
                            .apply_post_remove_living_doc_rewraps(
                                client,
                                ks,
                                opts,
                                passphrase,
                                channel_id,
                                &group,
                                &verified_rewraps,
                            )
                            .await;
                        let mut all_skipped: std::collections::BTreeSet<String> =
                            skipped_docs.into_iter().collect();
                        all_skipped.extend(hook_breaker.skipped_capture_docs.iter().cloned());
                        return Ok(RemoveCommitOutcome {
                            channel: reconciled_channel_dto(
                                channel_id,
                                &self.self_agent_id,
                                group.epoch().as_u64(),
                                new_leaves,
                            ),
                            rewrapped_docs: rewrapped,
                            skipped_docs: all_skipped.into_iter().collect(),
                            rewrap_error: rewrap_err,
                        });
                    }
                    if self.state.pending_commits.contains_key(channel_id) {
                        return Err(hook_breaker.attach_skipped_capture_hint(err));
                    }
                    let _ = self
                        .catch_up_commits_with_options(
                            client,
                            ks,
                            opts,
                            passphrase,
                            channel_id,
                            None,
                            true,
                            Some(hook_breaker),
                        )
                        .await
                        .map_err(|e| hook_breaker.attach_skipped_capture_hint(e))?;
                    group = self.load_channel_group(channel_id)?.ok_or_else(|| {
                        hook_breaker.attach_skipped_capture_hint(CliError::local(
                            ErrorCode::InternalError,
                            "missing group after catch-up",
                        ))
                    })?;
                    continue;
                }
                Err(err) if crate::mls_sync::is_definitive_non_cas_commit_refusal(&err) => {
                    // Any structured non-5xx server API refusal without a CAS `actual=` hint
                    // (including `409` unexpired `--expired-only`, `413`, `429`, `400`, `403`,
                    // `404`, `422`): verify `target_epoch` is empty on the commit log and clear
                    // staged state immediately so reads and sends on the channel stay unblocked.
                    if self
                        .settle_originating_non_cas_commit_refusal(
                            client,
                            ks,
                            opts,
                            passphrase,
                            channel_id,
                            &mut group,
                        )
                        .await?
                    {
                        if self.apply_staged_doc_pending_marks(channel_id, &staged_pending_marks) {
                            let _ = self.save(passphrase);
                        }
                        let (rewrapped, rewrap_err) = self
                            .apply_post_remove_living_doc_rewraps(
                                client,
                                ks,
                                opts,
                                passphrase,
                                channel_id,
                                &group,
                                &verified_rewraps,
                            )
                            .await;
                        let mut all_skipped: std::collections::BTreeSet<String> =
                            skipped_docs.into_iter().collect();
                        all_skipped.extend(hook_breaker.skipped_capture_docs.iter().cloned());
                        return Ok(RemoveCommitOutcome {
                            channel: reconciled_channel_dto(
                                channel_id,
                                &self.self_agent_id,
                                group.epoch().as_u64(),
                                new_leaves,
                            ),
                            rewrapped_docs: rewrapped,
                            skipped_docs: all_skipped.into_iter().collect(),
                            rewrap_error: rewrap_err,
                        });
                    }
                    return Err(hook_breaker.attach_skipped_capture_hint(err));
                }
                Err(err) => {
                    // Ambiguous transport, `5xx` (e.g. `503` disk pause), or non-JSON reply:
                    // inspect the commit log read-only in case the POST actually committed or a
                    // rival commit already occupied `target_epoch`; otherwise leave staged state
                    // on disk without replaying.
                    match self
                        .reconcile_pending_commit_observe_only(
                            client, ks, opts, passphrase, channel_id,
                        )
                        .await
                    {
                        Ok(true) => {
                            group = self.load_channel_group(channel_id)?.ok_or_else(|| {
                                CliError::local(
                                    ErrorCode::InternalError,
                                    "missing group after pending commit reconciliation",
                                )
                            })?;
                            if self.apply_staged_doc_pending_marks(channel_id, &staged_pending_marks)
                            {
                                let _ = self.save(passphrase);
                            }
                            let (rewrapped, rewrap_err) = self
                                .apply_post_remove_living_doc_rewraps(
                                    client,
                                    ks,
                                    opts,
                                    passphrase,
                                    channel_id,
                                    &group,
                                    &verified_rewraps,
                                )
                                .await;
                            let mut all_skipped: std::collections::BTreeSet<String> =
                                skipped_docs.into_iter().collect();
                            all_skipped.extend(hook_breaker.skipped_capture_docs.iter().cloned());
                            return Ok(RemoveCommitOutcome {
                                channel: reconciled_channel_dto(
                                    channel_id,
                                    &self.self_agent_id,
                                    group.epoch().as_u64(),
                                    new_leaves,
                                ),
                                rewrapped_docs: rewrapped,
                                skipped_docs: all_skipped.into_iter().collect(),
                                rewrap_error: rewrap_err,
                            });
                        }
                        Err(dropped_err) if dropped_err.body.code == ErrorCode::Conflict => {
                            return Err(hook_breaker.attach_skipped_capture_hint(dropped_err));
                        }
                        Ok(false) | Err(_) => {}
                    }
                    let err = self.attach_unsettled_staged_commit_hint(err, channel_id, true);
                    return Err(hook_breaker.attach_skipped_capture_hint(err));
                }
            }
        }
        Err(hook_breaker.attach_skipped_capture_hint(CliError::local(
            ErrorCode::Conflict,
            "exceeded maximum MLS Remove commit conflict retries",
        )))
    }
}
