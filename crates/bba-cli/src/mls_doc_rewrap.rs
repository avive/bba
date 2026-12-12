//! Pre-commit cryptographically verified Living Doc head and `edit_instructions` policy capture
//! plus post-commit version-pinned `E -> E+1` epoch re-wrapping on [`crate::mls_sync::MlsSession`].
//!
//! Fetches, authenticates, and decrypts the live doc revision and admin policy under pre-commit
//! epoch `E` strictly BEFORE advancing to `E+1`, then re-seals with exact `expected_version` /
//! `expected_policy_version` CAS pins so membership changes can never overwrite a newer editor
//! revision or disclose redacted text.

use crate::client::{BbaHttpClient, CliError, percent_encode};
use crate::keystore::LocalKeystoreState;
use crate::mls_state::{living_doc_envelope_b64_sha384, living_doc_envelope_sha384};
use crate::mls_sync::{MlsSession, now_unix_ms};
use crate::{GlobalOpts, keystore_err};
use bba_crypto::{
    MlsGroup, PROTOCOL_VERSION, aes256_gcm_open, aes256_gcm_seal,
    canonical_living_doc_policy_bytes, canonical_living_doc_put_bytes,
    canonical_living_doc_rollback_bytes, living_doc_aead_aad, living_doc_policy_aead_aad,
    verify_ml_dsa_87,
};
use bba_proto::{
    CipherSuiteId, ErrorCode, IdKind, LivingDocPolicyViewDto, LivingDocViewDto,
    PutLivingDocPolicyRequestDto, PutLivingDocRequestDto, b64_decode, b64_encode, parse_typed_id,
};
use bba_safety::{sanitize_pure_text, scan_local_prompt_injection, scan_outbound_dlp};
use serde_json::json;

/// Cryptographically authenticated, version-pinned Living Doc head and/or policy snapshot captured
/// strictly BEFORE advancing an MLS epoch (`E -> E+1`) so post-commit re-wrapping can never
/// overwrite a newer editor revision or disclose redacted text.
pub(crate) struct VerifiedDocRewrap {
    pub doc_name: String,
    pub policy: Option<(u64, String)>,
    pub doc: Option<(u64, u64, String)>,
}

/// Outcome of verifying, decrypting, pure-text sanitizing, and `[post_decrypt]`-screening a live
/// Living Doc head or `edit_instructions` policy under pre-commit epoch `E`.
enum LiveDocVerifyOutcome {
    /// Signature verified, decrypted, sanitized, and approved by `[post_decrypt]`.
    Approved { clean: String, digest: Vec<u8> },
    /// Signature verified, decrypted, and sanitized, but `[post_decrypt]` suffered a runtime
    /// failure (timeout, signal, spawn/I/O error, or malformed/truncated stdout). During member
    /// removal, the caller caches `(clean, digest)` without publishing so a later `sync-mls`
    /// re-screens it via `[post_decrypt]` + `[pre_send]` once the hook recovers; outside removal
    /// (`add-member`), the caller fails closed with `err`.
    HookRuntimeFailure {
        clean: String,
        digest: Vec<u8>,
        err: CliError,
    },
}

impl MlsSession {
    /// Best-effort pre-epoch-advance refresh of any legacy pre-upgrade cached Living Doc heads or
    /// policies at `group.epoch()` that lack a SHA-384 envelope digest (`ciphertext_sha384: None`).
    ///
    /// Fetches, verifies, decrypts, and re-records the live head/policy WITH its exact envelope
    /// digest under the outgoing epoch BEFORE advancing so legacy caches are not stranded by a
    /// member removal or epoch catch-up. Never returns an error so a bad or unreachable head cannot
    /// block a kick or commit catch-up.
    #[allow(
        clippy::too_many_arguments,
        reason = "best-effort pre-epoch digest hydration for legacy cached docs and policies"
    )]
    pub(crate) async fn refresh_legacy_digestless_doc_caches_at_current_epoch(
        &mut self,
        client: &BbaHttpClient,
        ks: &mut LocalKeystoreState,
        opts: &GlobalOpts,
        passphrase: &[u8],
        channel_id: &str,
        group: &MlsGroup,
    ) {
        let cur_epoch = group.epoch().as_u64();
        let pending = self
            .state
            .cached_docs_needing_digest_refresh_at_epoch(channel_id, cur_epoch);
        if pending.is_empty() {
            return;
        }
        let Ok(chn_raw) = parse_typed_id(IdKind::Channel, channel_id) else {
            return;
        };
        let post_decrypt_cfg = crate::hooks_runtime::load_post_decrypt_config(opts)
            .ok()
            .flatten();
        let now = now_unix_ms();
        let mut cache_updated = false;

        for (doc_name, doc_needs, pol_needs) in pending {
            let Ok(cur_key) = self.mls.derive_living_doc_key(group, chn_raw, &doc_name) else {
                continue;
            };
            if pol_needs {
                match client
                    .authed_get_json::<LivingDocPolicyViewDto>(
                        &format!(
                            "/v1/channels/{}/docs/{}/policy",
                            percent_encode(channel_id),
                            percent_encode(&doc_name)
                        ),
                        ks,
                        &opts.keystore_path,
                        passphrase,
                    )
                    .await
                {
                    Ok(pol) if pol.mls_epoch == cur_epoch => {
                        if let Ok(LiveDocVerifyOutcome::Approved { clean, digest }) = self
                            .verify_and_decrypt_live_policy(
                                client,
                                ks,
                                opts,
                                passphrase,
                                channel_id,
                                chn_raw,
                                &doc_name,
                                &cur_key,
                                &pol,
                                post_decrypt_cfg.as_ref(),
                            )
                            .await
                        {
                            self.state.record_doc_policy(
                                channel_id,
                                &doc_name,
                                pol.policy_version,
                                pol.mls_epoch,
                                clean,
                                now,
                                Some(digest),
                            );
                            cache_updated = true;
                        }
                    }
                    Err(err) if err.parsed_from_api_error && err.server_http_status == Some(404) => {
                        cache_updated |= self.state.evict_doc_policy_cache(channel_id, &doc_name);
                    }
                    _ => {}
                }
            }
            if doc_needs {
                match client
                    .authed_get_json::<LivingDocViewDto>(
                        &format!(
                            "/v1/channels/{}/docs/{}",
                            percent_encode(channel_id),
                            percent_encode(&doc_name)
                        ),
                        ks,
                        &opts.keystore_path,
                        passphrase,
                    )
                    .await
                {
                    Ok(doc) if doc.mls_epoch == cur_epoch => {
                        if let Ok(LiveDocVerifyOutcome::Approved { clean, digest }) = self
                            .verify_and_decrypt_live_doc(
                                client,
                                ks,
                                opts,
                                passphrase,
                                channel_id,
                                chn_raw,
                                &doc_name,
                                &cur_key,
                                &doc,
                                post_decrypt_cfg.as_ref(),
                            )
                            .await
                        {
                            self.state.record_doc_snapshot(
                                channel_id,
                                &doc_name,
                                doc.version,
                                doc.mls_epoch,
                                clean,
                                now,
                                Some(digest),
                            );
                            cache_updated = true;
                        }
                    }
                    Err(err) if err.parsed_from_api_error && err.server_http_status == Some(404) => {
                        cache_updated |= self.state.evict_doc_snapshots_only(channel_id, &doc_name);
                    }
                    _ => {}
                }
            }
        }
        if cache_updated {
            let _ = self.save(passphrase);
        }
    }

    #[allow(
        clippy::too_many_arguments,
        reason = "verifies signature, decrypts, sanitizes, and runs post_decrypt on a live policy at current epoch"
    )]
    async fn verify_and_decrypt_live_policy(
        &mut self,
        client: &BbaHttpClient,
        ks: &mut LocalKeystoreState,
        opts: &GlobalOpts,
        passphrase: &[u8],
        channel_id: &str,
        chn_raw: u64,
        doc_name: &str,
        cur_key: &[u8; 32],
        pol: &LivingDocPolicyViewDto,
        post_decrypt_cfg: Option<&crate::hooks_config::PostDecryptHookConfig>,
    ) -> Result<LiveDocVerifyOutcome, CliError> {
        let admin_aid = parse_typed_id(IdKind::Agent, &pol.admin_agent_id).map_err(|e| {
            CliError::local(
                ErrorCode::InvalidSignature,
                format!("invalid policy admin_agent_id on `{doc_name}`: {e}"),
            )
        })?;
        let admin_did = parse_typed_id(IdKind::Device, &pol.admin_device_id).map_err(|e| {
            CliError::local(
                ErrorCode::InvalidSignature,
                format!("invalid policy admin_device_id on `{doc_name}`: {e}"),
            )
        })?;
        let nonce_v = b64_decode(&pol.nonce_b64).map_err(|e| {
            CliError::local(
                ErrorCode::InvalidSignature,
                format!("invalid policy nonce_b64 on `{doc_name}`: {e}"),
            )
        })?;
        let nonce = <[u8; 12]>::try_from(nonce_v).map_err(|_| {
            CliError::local(
                ErrorCode::InvalidSignature,
                format!("invalid policy nonce length on `{doc_name}`"),
            )
        })?;
        let ct = b64_decode(&pol.ciphertext_b64).map_err(|e| {
            CliError::local(
                ErrorCode::InvalidSignature,
                format!("invalid policy ciphertext_b64 on `{doc_name}`: {e}"),
            )
        })?;
        let sig = b64_decode(&pol.admin_signature_b64).map_err(|e| {
            CliError::local(
                ErrorCode::InvalidSignature,
                format!("invalid policy admin_signature_b64 on `{doc_name}`: {e}"),
            )
        })?;
        let admin_pk = self
            .resolve_device_pubkey(client, ks, opts, passphrase, admin_aid, admin_did)
            .await?;
        let sign_bytes = canonical_living_doc_policy_bytes(
            PROTOCOL_VERSION,
            pol.signature_suite,
            chn_raw,
            doc_name,
            pol.policy_version.saturating_sub(1),
            pol.mls_epoch,
            &nonce,
            &ct,
        );
        verify_ml_dsa_87(&admin_pk, &sign_bytes, &sig).map_err(|_| {
            CliError::local(
                ErrorCode::InvalidSignature,
                format!("failed to verify live policy signature on `{doc_name}` before MLS commit"),
            )
        })?;
        let aad = living_doc_policy_aead_aad(chn_raw, doc_name, pol.policy_version, pol.mls_epoch);
        let plain = aes256_gcm_open(cur_key, &nonce, &aad, &ct).map_err(|_| {
            CliError::local(
                ErrorCode::InvalidSignature,
                format!(
                    "failed to decrypt live policy on `{doc_name}` at epoch {} before MLS commit",
                    pol.mls_epoch
                ),
            )
        })?;
        let raw_utf8 = String::from_utf8(plain).map_err(|_| {
            CliError::local(
                ErrorCode::PureTextViolation,
                format!("live policy on `{doc_name}` is not valid UTF-8"),
            )
        })?;
        let clean = sanitize_pure_text(&raw_utf8).map_err(|e| {
            CliError::local(
                ErrorCode::PureTextViolation,
                format!("live policy on `{doc_name}` failed pure-text check: {e}"),
            )
        })?;
        let pol_pi = scan_local_prompt_injection(&clean);
        let pol_src = living_doc_policy_post_decrypt_source(channel_id, doc_name, pol.policy_version);
        let pol_pd = crate::hooks_runtime::apply_post_decrypt_hook(
            post_decrypt_cfg,
            &pol_src,
            LIVING_DOC_HOOK_LANE,
            &pol_src,
            &clean,
            &pol_pi,
        )
        .await?;
        let digest = living_doc_envelope_sha384(&nonce, &ct);
        if pol_pd.hook_failed {
            let err = CliError::local(
                ErrorCode::PureTextViolation,
                format!(
                    "post_decrypt hook failed closed (runtime error/timeout) on live policy `{doc_name}` pv{}; refusing to re-wrap without screening",
                    pol.policy_version
                ),
            )
            .with_hook_runtime_failure();
            return Ok(LiveDocVerifyOutcome::HookRuntimeFailure { clean, digest, err });
        }
        if pol_pd.quarantined {
            return Err(CliError::local(
                ErrorCode::PureTextViolation,
                format!(
                    "post_decrypt hook quarantined live policy on `{doc_name}` pv{}; refusing to cache or re-wrap before MLS commit",
                    pol.policy_version
                ),
            ));
        }
        Ok(LiveDocVerifyOutcome::Approved { clean, digest })
    }

    #[allow(
        clippy::too_many_arguments,
        reason = "verifies signature, decrypts, sanitizes, and runs post_decrypt on a live doc at current epoch"
    )]
    async fn verify_and_decrypt_live_doc(
        &mut self,
        client: &BbaHttpClient,
        ks: &mut LocalKeystoreState,
        opts: &GlobalOpts,
        passphrase: &[u8],
        channel_id: &str,
        chn_raw: u64,
        doc_name: &str,
        cur_key: &[u8; 32],
        doc: &LivingDocViewDto,
        post_decrypt_cfg: Option<&crate::hooks_config::PostDecryptHookConfig>,
    ) -> Result<LiveDocVerifyOutcome, CliError> {
        let author_aid = parse_typed_id(IdKind::Agent, &doc.author_agent_id).map_err(|e| {
            CliError::local(
                ErrorCode::InvalidSignature,
                format!("invalid doc author_agent_id on `{doc_name}`: {e}"),
            )
        })?;
        let nonce_v = b64_decode(&doc.nonce_b64).map_err(|e| {
            CliError::local(
                ErrorCode::InvalidSignature,
                format!("invalid doc nonce_b64 on `{doc_name}`: {e}"),
            )
        })?;
        let nonce = <[u8; 12]>::try_from(nonce_v).map_err(|_| {
            CliError::local(
                ErrorCode::InvalidSignature,
                format!("invalid doc nonce length on `{doc_name}`"),
            )
        })?;
        let ct = b64_decode(&doc.ciphertext_b64).map_err(|e| {
            CliError::local(
                ErrorCode::InvalidSignature,
                format!("invalid doc ciphertext_b64 on `{doc_name}`: {e}"),
            )
        })?;
        let sig = b64_decode(&doc.author_signature_b64).map_err(|e| {
            CliError::local(
                ErrorCode::InvalidSignature,
                format!("invalid doc author_signature_b64 on `{doc_name}`: {e}"),
            )
        })?;
        self.prefetch_agent_keys(client, ks, opts, passphrase, author_aid)
            .await?;
        let sign_bytes = if let Some(target_ver) = doc.is_rollback_to {
            canonical_living_doc_rollback_bytes(
                PROTOCOL_VERSION,
                CipherSuiteId::MlDsa87,
                chn_raw,
                doc_name,
                target_ver,
                doc.version.saturating_sub(1),
                doc.policy_version,
                doc.mls_epoch,
                &nonce,
                &ct,
            )
        } else {
            canonical_living_doc_put_bytes(
                PROTOCOL_VERSION,
                CipherSuiteId::MlDsa87,
                chn_raw,
                doc_name,
                doc.version.saturating_sub(1),
                doc.policy_version,
                doc.mls_epoch,
                &nonce,
                &ct,
            )
        };
        let keys_snap = self.device_keys_snapshot();
        let sig_valid = keys_snap
            .iter()
            .filter(|((aid, _), _)| *aid == author_aid)
            .any(|(_, pk)| verify_ml_dsa_87(pk, &sign_bytes, &sig).is_ok());
        if !sig_valid {
            return Err(CliError::local(
                ErrorCode::InvalidSignature,
                format!(
                    "failed to verify live doc `{doc_name}` v{} signature before MLS commit",
                    doc.version
                ),
            ));
        }
        let aad = living_doc_aead_aad(chn_raw, doc_name, doc.version, doc.mls_epoch);
        let plain = aes256_gcm_open(cur_key, &nonce, &aad, &ct).map_err(|_| {
            CliError::local(
                ErrorCode::InvalidSignature,
                format!(
                    "failed to decrypt live doc `{doc_name}` v{} at epoch {} before MLS commit",
                    doc.version, doc.mls_epoch
                ),
            )
        })?;
        let raw_utf8 = String::from_utf8(plain).map_err(|_| {
            CliError::local(
                ErrorCode::PureTextViolation,
                format!("live doc `{doc_name}` is not valid UTF-8"),
            )
        })?;
        let clean = sanitize_pure_text(&raw_utf8).map_err(|e| {
            CliError::local(
                ErrorCode::PureTextViolation,
                format!("live doc `{doc_name}` failed pure-text check: {e}"),
            )
        })?;
        let doc_pi = scan_local_prompt_injection(&clean);
        let doc_src = living_doc_post_decrypt_source(channel_id, doc_name, doc.version);
        let doc_pd = crate::hooks_runtime::apply_post_decrypt_hook(
            post_decrypt_cfg,
            &doc_src,
            LIVING_DOC_HOOK_LANE,
            &doc_src,
            &clean,
            &doc_pi,
        )
        .await?;
        let digest = living_doc_envelope_sha384(&nonce, &ct);
        if doc_pd.hook_failed {
            let err = CliError::local(
                ErrorCode::PureTextViolation,
                format!(
                    "post_decrypt hook failed closed (runtime error/timeout) on live doc `{doc_name}` v{}; refusing to re-wrap without screening",
                    doc.version
                ),
            )
            .with_hook_runtime_failure();
            return Ok(LiveDocVerifyOutcome::HookRuntimeFailure { clean, digest, err });
        }
        if doc_pd.quarantined {
            return Err(CliError::local(
                ErrorCode::PureTextViolation,
                format!(
                    "post_decrypt hook quarantined live doc `{doc_name}` v{}; refusing to cache or re-wrap before MLS commit",
                    doc.version
                ),
            ));
        }
        Ok(LiveDocVerifyOutcome::Approved { clean, digest })
    }

    /// Fetch, cryptographically verify, and decrypt live Living Doc policies and heads under the
    /// PRE-COMMIT epoch `E` BEFORE advancing to `E+1`. Never substitutes stale cached text for a
    /// newer live revision.
    ///
    /// When `best_effort_for_remove` is `true` (used during `bba channel remove-member` /
    /// `bba stream evict-pending`), a live or cached doc head or `edit_instructions` policy that
    /// fails content/signature/quarantine/DLP/hook policy screening (or returns structured
    /// `403`/`404`) is skipped with a stderr notice instead of aborting the removal commit, so a
    /// vandal or rogue co-admin can never block their own removal while legitimate unread edits are
    /// still captured, cached, and re-sealed into `E+1`. If a `[post_decrypt]` or `[pre_send]`
    /// hook suffers a runtime failure (timeout/signal/spawn error or malformed/truncated stdout)
    /// during member removal, the entry is likewise skipped for EVERY author (preventing crafted
    /// payloads or laundered re-seals from blocking removal) while its verified plaintext and
    /// SHA-384 envelope digest stay cached in `mls-state.enc` without being published so a later
    /// `bba channel sync-mls` re-screens and re-seals it once the hook recovers.
    #[allow(
        clippy::too_many_arguments,
        reason = "authenticates and decrypts live Living Doc heads and policies under current epoch E prior to epoch advance"
    )]
    pub(crate) async fn prepare_verified_living_doc_rewraps(
        &mut self,
        client: &BbaHttpClient,
        ks: &mut LocalKeystoreState,
        opts: &GlobalOpts,
        passphrase: &[u8],
        channel_id: &str,
        group: &MlsGroup,
        best_effort_for_remove: bool,
    ) -> Result<Vec<VerifiedDocRewrap>, CliError> {
        let chn_raw = parse_typed_id(IdKind::Channel, channel_id)
            .map_err(|e| CliError::local(ErrorCode::InvalidIdPrefix, e.to_string()))?;
        let cur_epoch = group.epoch().as_u64();
        let post_decrypt_cfg = crate::hooks_runtime::load_post_decrypt_config(opts)?;
        let doc_names = self.state.cached_doc_names_for_channel(channel_id);
        let mut plan = Vec::new();
        let mut cache_updated = false;
        let now = now_unix_ms();

        for doc_name in doc_names {
            let cur_key = self
                .mls
                .derive_living_doc_key(group, chn_raw, &doc_name)
                .map_err(|e| CliError::local(ErrorCode::InternalError, e.to_string()))?;

            let mut planned_pol: Option<(u64, String)> = None;
            let mut live_pol_ver = 0u64;
            match client
                .authed_get_json::<LivingDocPolicyViewDto>(
                    &format!(
                        "/v1/channels/{}/docs/{}/policy",
                        percent_encode(channel_id),
                        percent_encode(&doc_name)
                    ),
                    ks,
                    &opts.keystore_path,
                    passphrase,
                )
                .await
            {
                Ok(pol) => {
                    live_pol_ver = pol.policy_version;
                    if pol.mls_epoch == cur_epoch {
                        match self
                            .verify_and_decrypt_live_policy(
                                client,
                                ks,
                                opts,
                                passphrase,
                                channel_id,
                                chn_raw,
                                &doc_name,
                                &cur_key,
                                &pol,
                                post_decrypt_cfg.as_ref(),
                            )
                            .await
                        {
                            Ok(LiveDocVerifyOutcome::Approved { clean, digest }) => {
                                self.state.record_doc_policy(
                                    channel_id,
                                    &doc_name,
                                    pol.policy_version,
                                    pol.mls_epoch,
                                    clean.clone(),
                                    now,
                                    Some(digest),
                                );
                                cache_updated = true;
                                planned_pol = Some((pol.policy_version, clean));
                            }
                            Ok(LiveDocVerifyOutcome::HookRuntimeFailure { clean, digest, err })
                                if best_effort_for_remove =>
                            {
                                // Preserve the signature-verified plaintext + envelope digest in
                                // `mls-state.enc` without publishing so a later `sync-mls` can
                                // re-screen via `[post_decrypt]` + `[pre_send]` once the hook
                                // recovers, while never letting a hook timeout/crash block removal.
                                self.state.record_doc_policy(
                                    channel_id,
                                    &doc_name,
                                    pol.policy_version,
                                    pol.mls_epoch,
                                    clean,
                                    now,
                                    Some(digest),
                                );
                                cache_updated = true;
                                eprintln!(
                                    "bba doc: skipping live policy re-wrap for {channel_id}/{doc_name} (pv{}) during member removal after hook runtime failure ({}: {}); verified plaintext was cached locally for re-screening on the next `bba channel sync-mls --channel {channel_id}`",
                                    pol.policy_version,
                                    err.body.code.wire_name(),
                                    err.body.message
                                );
                            }
                            Ok(LiveDocVerifyOutcome::HookRuntimeFailure { err, .. }) => {
                                if cache_updated {
                                    let _ = self.save(passphrase);
                                }
                                return Err(err);
                            }
                            Err(err)
                                if best_effort_for_remove
                                    && is_doc_content_or_policy_refusal(&err) =>
                            {
                                eprintln!(
                                    "bba doc: skipping live policy re-wrap for {channel_id}/{doc_name} (pv{}) during member removal ({}: {}); removal will proceed and the policy can be re-published via `bba doc policy-put`",
                                    pol.policy_version,
                                    err.body.code.wire_name(),
                                    err.body.message
                                );
                            }
                            Err(err) => {
                                if cache_updated {
                                    let _ = self.save(passphrase);
                                }
                                return Err(err);
                            }
                        }
                    } else if pol.mls_epoch < cur_epoch
                        && let Some(cached) = self.state.get_doc_policy(channel_id, &doc_name)
                        && cached.policy_version == pol.policy_version
                        && cached.mls_epoch == pol.mls_epoch
                    {
                        if cached.matches_envelope_b64(&pol.nonce_b64, &pol.ciphertext_b64) {
                            if is_quarantined_doc_placeholder(&cached.body_markdown) {
                                eprintln!(
                                    "bba doc: skipping cached policy re-wrap for {channel_id}/{doc_name} (pv{}): cached entry holds a pre-upgrade quarantine placeholder; policy remains on epoch {} until re-published via `bba doc policy-put`",
                                    pol.policy_version, pol.mls_epoch
                                );
                            } else {
                                // Strictly verified exact version+epoch match in local cache — still
                                // re-check current `[post_decrypt]` quarantine policy before re-wrapping.
                                let pol_src = living_doc_policy_post_decrypt_source(
                                    channel_id,
                                    &doc_name,
                                    pol.policy_version,
                                );
                                match screen_cached_rewrap_post_decrypt(
                                    post_decrypt_cfg.as_ref(),
                                    &pol_src,
                                    &cached.body_markdown,
                                    &format!("cached policy on `{doc_name}` pv{}", pol.policy_version),
                                )
                                .await
                                {
                                    Ok(()) => {
                                        planned_pol =
                                            Some((pol.policy_version, cached.body_markdown.clone()));
                                    }
                                    Err(err)
                                        if best_effort_for_remove
                                            && (is_doc_content_or_policy_refusal(&err)
                                                || err.hook_runtime_failure) =>
                                    {
                                        eprintln!(
                                            "bba doc: skipping cached policy re-wrap for {channel_id}/{doc_name} (pv{}) during member removal ({}: {}); removal will proceed and cached plaintext remains for retry via `bba channel sync-mls --channel {channel_id}` or `bba doc policy-put`",
                                            pol.policy_version,
                                            err.body.code.wire_name(),
                                            err.body.message
                                        );
                                    }
                                    Err(err) => {
                                        if cache_updated {
                                            let _ = self.save(passphrase);
                                        }
                                        return Err(err);
                                    }
                                }
                            }
                        } else if cached.ciphertext_sha384.is_none() {
                            eprintln!(
                                "bba doc: skipping cached policy re-wrap for {channel_id}/{doc_name} (pv{}): cached entry lacks SHA-384 envelope digest; re-publish via `bba doc policy-put`",
                                pol.policy_version
                            );
                        }
                    }
                }
                Err(err) if err.parsed_from_api_error && err.server_http_status == Some(404) => {
                    if self.state.evict_doc_policy_cache(channel_id, &doc_name) {
                        cache_updated = true;
                    }
                }
                Err(err)
                    if best_effort_for_remove
                        && err.parsed_from_api_error
                        && err.body.code == ErrorCode::Forbidden =>
                {
                    eprintln!(
                        "bba doc: skipping live policy fetch for {channel_id}/{doc_name} during member removal ({}: {}); removal will proceed",
                        err.body.code.wire_name(),
                        err.body.message
                    );
                }
                Err(err) => {
                    if cache_updated {
                        let _ = self.save(passphrase);
                    }
                    return Err(err);
                }
            }

            let mut planned_doc: Option<(u64, u64, String)> = None;
            match client
                .authed_get_json::<LivingDocViewDto>(
                    &format!(
                        "/v1/channels/{}/docs/{}",
                        percent_encode(channel_id),
                        percent_encode(&doc_name)
                    ),
                    ks,
                    &opts.keystore_path,
                    passphrase,
                )
                .await
            {
                Ok(doc) => {
                    let doc_pol_ver = doc
                        .policy
                        .as_ref()
                        .map(|p| p.policy_version)
                        .unwrap_or(live_pol_ver);
                    if doc.mls_epoch == cur_epoch {
                        match self
                            .verify_and_decrypt_live_doc(
                                client,
                                ks,
                                opts,
                                passphrase,
                                channel_id,
                                chn_raw,
                                &doc_name,
                                &cur_key,
                                &doc,
                                post_decrypt_cfg.as_ref(),
                            )
                            .await
                        {
                            Ok(LiveDocVerifyOutcome::Approved { clean, digest }) => {
                                self.state.record_doc_snapshot(
                                    channel_id,
                                    &doc_name,
                                    doc.version,
                                    doc.mls_epoch,
                                    clean.clone(),
                                    now,
                                    Some(digest),
                                );
                                cache_updated = true;
                                planned_doc = Some((doc.version, doc_pol_ver, clean));
                            }
                            Ok(LiveDocVerifyOutcome::HookRuntimeFailure { clean, digest, err })
                                if best_effort_for_remove =>
                            {
                                // Preserve the signature-verified plaintext + envelope digest in
                                // `mls-state.enc` without publishing so a later `sync-mls` can
                                // re-screen via `[post_decrypt]` + `[pre_send]` once the hook
                                // recovers, while never letting a hook timeout/crash block removal.
                                self.state.record_doc_snapshot(
                                    channel_id,
                                    &doc_name,
                                    doc.version,
                                    doc.mls_epoch,
                                    clean,
                                    now,
                                    Some(digest),
                                );
                                cache_updated = true;
                                eprintln!(
                                    "bba doc: skipping live doc head re-wrap for {channel_id}/{doc_name} (v{}) during member removal after hook runtime failure ({}: {}); verified plaintext was cached locally for re-screening on the next `bba channel sync-mls --channel {channel_id}`",
                                    doc.version,
                                    err.body.code.wire_name(),
                                    err.body.message
                                );
                            }
                            Ok(LiveDocVerifyOutcome::HookRuntimeFailure { err, .. }) => {
                                if cache_updated {
                                    let _ = self.save(passphrase);
                                }
                                return Err(err);
                            }
                            Err(err)
                                if best_effort_for_remove
                                    && is_doc_content_or_policy_refusal(&err) =>
                            {
                                eprintln!(
                                    "bba doc: skipping live doc head re-wrap for {channel_id}/{doc_name} (v{}) during member removal ({}: {}); removal will proceed and the doc can be repaired via `bba doc rollback` (if an earlier clean snapshot is cached) or `bba doc put`",
                                    doc.version,
                                    err.body.code.wire_name(),
                                    err.body.message
                                );
                            }
                            Err(err) => {
                                if cache_updated {
                                    let _ = self.save(passphrase);
                                }
                                return Err(err);
                            }
                        }
                    } else if doc.mls_epoch < cur_epoch
                        && let Some(cached) =
                            self.state
                                .get_doc_snapshot(channel_id, &doc_name, doc.version)
                        && cached.mls_epoch == doc.mls_epoch
                    {
                        if cached.matches_envelope_b64(&doc.nonce_b64, &doc.ciphertext_b64) {
                            if is_quarantined_doc_placeholder(&cached.body_markdown) {
                                eprintln!(
                                    "bba doc: skipping cached doc re-wrap for {channel_id}/{doc_name} (v{}): cached entry holds a pre-upgrade quarantine placeholder; doc remains on epoch {} until re-published via `bba doc put`",
                                    doc.version, doc.mls_epoch
                                );
                            } else {
                                // Strictly verified exact version+epoch match in local cache — still
                                // re-check current `[post_decrypt]` quarantine policy before re-wrapping.
                                let doc_src = living_doc_post_decrypt_source(
                                    channel_id,
                                    &doc_name,
                                    doc.version,
                                );
                                match screen_cached_rewrap_post_decrypt(
                                    post_decrypt_cfg.as_ref(),
                                    &doc_src,
                                    &cached.body_markdown,
                                    &format!("cached doc `{doc_name}` v{}", doc.version),
                                )
                                .await
                                {
                                    Ok(()) => {
                                        planned_doc = Some((
                                            doc.version,
                                            doc_pol_ver,
                                            cached.body_markdown.clone(),
                                        ));
                                    }
                                    Err(err)
                                        if best_effort_for_remove
                                            && (is_doc_content_or_policy_refusal(&err)
                                                || err.hook_runtime_failure) =>
                                    {
                                        eprintln!(
                                            "bba doc: skipping cached doc head re-wrap for {channel_id}/{doc_name} (v{}) during member removal ({}: {}); removal will proceed and cached plaintext remains for retry via `bba channel sync-mls --channel {channel_id}`, `bba doc rollback`, or `bba doc put`",
                                            doc.version,
                                            err.body.code.wire_name(),
                                            err.body.message
                                        );
                                    }
                                    Err(err) => {
                                        if cache_updated {
                                            let _ = self.save(passphrase);
                                        }
                                        return Err(err);
                                    }
                                }
                            }
                        } else if cached.ciphertext_sha384.is_none() {
                            eprintln!(
                                "bba doc: skipping cached doc re-wrap for {channel_id}/{doc_name} (v{}): cached entry lacks SHA-384 envelope digest; re-publish via `bba doc put`",
                                doc.version
                            );
                        }
                    }
                }
                Err(err) if err.parsed_from_api_error && err.server_http_status == Some(404) => {
                    cache_updated |= self.state.evict_doc_snapshots_only(channel_id, &doc_name);
                }
                Err(err)
                    if best_effort_for_remove
                        && err.parsed_from_api_error
                        && err.body.code == ErrorCode::Forbidden =>
                {
                    eprintln!(
                        "bba doc: skipping live doc fetch for {channel_id}/{doc_name} during member removal ({}: {}); removal will proceed",
                        err.body.code.wire_name(),
                        err.body.message
                    );
                }
                Err(err) => {
                    if cache_updated {
                        let _ = self.save(passphrase);
                    }
                    return Err(err);
                }
            }

            if let Some((pol_ver, ref pol_plain)) = planned_pol
                && let Err(err) =
                    screen_outbound_rewrap(opts, channel_id, "doc policy-put", &doc_name, pol_plain)
                        .await
            {
                if best_effort_for_remove
                    && (is_doc_content_or_policy_refusal(&err) || err.hook_runtime_failure)
                {
                    let recovery = if err.hook_runtime_failure {
                        format!(
                            "verified plaintext remains cached locally for re-screening on the next `bba channel sync-mls --channel {channel_id}`"
                        )
                    } else {
                        "the policy can be re-published via `bba doc policy-put`".to_string()
                    };
                    eprintln!(
                        "bba doc: skipping live policy re-wrap for {channel_id}/{doc_name} (pv{pol_ver}) during member removal ({}: {}); removal will proceed and {recovery}",
                        err.body.code.wire_name(),
                        err.body.message
                    );
                    planned_pol = None;
                } else {
                    if cache_updated {
                        let _ = self.save(passphrase);
                    }
                    return Err(err);
                }
            }
            if let Some((doc_ver, _, ref doc_plain)) = planned_doc
                && let Err(err) =
                    screen_outbound_rewrap(opts, channel_id, "doc put", &doc_name, doc_plain).await
            {
                if best_effort_for_remove
                    && (is_doc_content_or_policy_refusal(&err) || err.hook_runtime_failure)
                {
                    let recovery = if err.hook_runtime_failure {
                        format!(
                            "verified plaintext remains cached locally for re-screening on the next `bba channel sync-mls --channel {channel_id}`"
                        )
                    } else {
                        "the doc can be repaired via `bba doc rollback` (if an earlier clean snapshot is cached) or `bba doc put`".to_string()
                    };
                    eprintln!(
                        "bba doc: skipping live doc head re-wrap for {channel_id}/{doc_name} (v{doc_ver}) during member removal ({}: {}); removal will proceed and {recovery}",
                        err.body.code.wire_name(),
                        err.body.message
                    );
                    planned_doc = None;
                } else {
                    if cache_updated {
                        let _ = self.save(passphrase);
                    }
                    return Err(err);
                }
            }
            if planned_pol.is_some() || planned_doc.is_some() {
                plan.push(VerifiedDocRewrap {
                    doc_name,
                    policy: planned_pol,
                    doc: planned_doc,
                });
            }
        }
        if cache_updated {
            self.save(passphrase)?;
        }
        Ok(plan)
    }

    /// Re-wrap pre-verified Living Doc policies and heads into the newly advanced `group.epoch()`
    /// using strictly the verified `expected_policy_version` / `expected_version` CAS pins.
    /// Preserves version conflicts (never overwriting concurrent edits) and surfaces retryable
    /// errors while keeping the committed epoch and verified snapshots safely persisted.
    #[allow(
        clippy::too_many_arguments,
        reason = "applies version-pinned Living Doc re-wraps under the new MLS-Exporter epoch"
    )]
    pub(crate) async fn apply_verified_living_doc_rewraps(
        &mut self,
        client: &BbaHttpClient,
        ks: &mut LocalKeystoreState,
        opts: &GlobalOpts,
        passphrase: &[u8],
        channel_id: &str,
        group: &MlsGroup,
        plan: &[VerifiedDocRewrap],
    ) -> Result<Vec<String>, CliError> {
        let (rewrapped, maybe_err) = self
            .apply_verified_living_doc_rewraps_detailed(
                client, ks, opts, passphrase, channel_id, group, plan,
            )
            .await?;
        if let Some(err) = maybe_err {
            return Err(err);
        }
        Ok(rewrapped)
    }

    /// Detailed variant of [`Self::apply_verified_living_doc_rewraps`] returning BOTH the list of
    /// docs that were successfully re-sealed AND the highest-priority per-doc error (if any), so
    /// post-commit removal paths can preserve `rewrapped_docs` and report `rewrap_error` without
    /// discarding partial success or exiting non-zero after an already-committed removal.
    #[allow(
        clippy::too_many_arguments,
        reason = "applies version-pinned Living Doc re-wraps under the new MLS-Exporter epoch and preserves partial progress"
    )]
    pub(crate) async fn apply_verified_living_doc_rewraps_detailed(
        &mut self,
        client: &BbaHttpClient,
        ks: &mut LocalKeystoreState,
        opts: &GlobalOpts,
        passphrase: &[u8],
        channel_id: &str,
        group: &MlsGroup,
        plan: &[VerifiedDocRewrap],
    ) -> Result<(Vec<String>, Option<CliError>), CliError> {
        let chn_raw = parse_typed_id(IdKind::Channel, channel_id)
            .map_err(|e| CliError::local(ErrorCode::InvalidIdPrefix, e.to_string()))?;
        let new_epoch = group.epoch().as_u64();
        let mut rewrapped = Vec::new();
        let mut settled_updated = false;
        let mut first_err: Option<CliError> = None;
        let mut first_benign_err: Option<CliError> = None;

        for item in plan {
            let key = self
                .mls
                .derive_living_doc_key(group, chn_raw, &item.doc_name)
                .map_err(|e| CliError::local(ErrorCode::InternalError, e.to_string()))?;
            let dev_signer = ks.device_signer().map_err(keystore_err)?;
            let mut active_policy_version = item.doc.as_ref().map(|(_, pv, _)| *pv).unwrap_or(0);
            let mut touched = false;

            if let Some((expected_pv, ref pol_plain)) = item.policy {
                let next_pv = expected_pv.saturating_add(1);
                let aad = living_doc_policy_aead_aad(chn_raw, &item.doc_name, next_pv, new_epoch);
                let (nonce, ct) = aes256_gcm_seal(&key, &aad, pol_plain.as_bytes())
                    .map_err(|e| CliError::local(ErrorCode::InternalError, e.to_string()))?;
                let sign_bytes = canonical_living_doc_policy_bytes(
                    PROTOCOL_VERSION,
                    CipherSuiteId::MlDsa87,
                    chn_raw,
                    &item.doc_name,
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
                match client
                    .authed_put_json::<_, LivingDocPolicyViewDto>(
                        &format!(
                            "/v1/channels/{}/docs/{}/policy",
                            percent_encode(channel_id),
                            percent_encode(&item.doc_name)
                        ),
                        &req,
                        ks,
                        &opts.keystore_path,
                        passphrase,
                    )
                    .await
                {
                    Ok(updated_pol) => {
                        active_policy_version = updated_pol.policy_version;
                        let digest = living_doc_envelope_b64_sha384(
                            &updated_pol.nonce_b64,
                            &updated_pol.ciphertext_b64,
                        )
                        .or_else(|| Some(living_doc_envelope_sha384(&nonce, &ct)));
                        self.state.record_doc_policy(
                            channel_id,
                            &item.doc_name,
                            updated_pol.policy_version,
                            new_epoch,
                            pol_plain.clone(),
                            now_unix_ms(),
                            digest,
                        );
                        touched = true;
                    }
                    Err(err) => {
                        if err.parsed_from_api_error && err.body.code == ErrorCode::Forbidden {
                            settled_updated |= self.state.mark_doc_rewrap_settled_at_epoch(
                                channel_id,
                                &item.doc_name,
                                true,
                                new_epoch,
                            );
                            if first_benign_err.is_none() {
                                first_benign_err = Some(err);
                            }
                            // A non-admin member may have cached a policy while reading a doc on an
                            // `AllMembers` channel; `403 Forbidden` on policy re-seal leaves the
                            // server's `policy_version` unchanged (`active_policy_version` still
                            // matches), so continue re-sealing the doc head instead of skipping it.
                        } else if err.parsed_from_api_error && err.body.code == ErrorCode::Conflict
                        {
                            // Do not mark settled on `409 Conflict` (the policy version or epoch
                            // may still need re-seal on the next pass), and keep `409` in the
                            // benign bucket so it never hides a real `429`/`5xx` on another doc.
                            if first_benign_err.is_none() {
                                first_benign_err = Some(err);
                            }
                            continue;
                        } else {
                            if first_err.is_none() {
                                first_err = Some(err);
                            }
                            continue;
                        }
                    }
                }
            }

            if let Some((expected_v, _orig_pv, ref doc_plain)) = item.doc {
                let next_v = expected_v.saturating_add(1);
                let aad = living_doc_aead_aad(chn_raw, &item.doc_name, next_v, new_epoch);
                let (nonce, ct) = aes256_gcm_seal(&key, &aad, doc_plain.as_bytes())
                    .map_err(|e| CliError::local(ErrorCode::InternalError, e.to_string()))?;
                let sign_bytes = canonical_living_doc_put_bytes(
                    PROTOCOL_VERSION,
                    CipherSuiteId::MlDsa87,
                    chn_raw,
                    &item.doc_name,
                    expected_v,
                    active_policy_version,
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
                    policy_version: active_policy_version,
                    mls_epoch: new_epoch,
                    nonce_b64: b64_encode(&nonce),
                    ciphertext_b64: b64_encode(&ct),
                    author_signature_b64: b64_encode(&sig),
                };
                match client
                    .authed_put_json::<_, LivingDocViewDto>(
                        &format!(
                            "/v1/channels/{}/docs/{}",
                            percent_encode(channel_id),
                            percent_encode(&item.doc_name)
                        ),
                        &req,
                        ks,
                        &opts.keystore_path,
                        passphrase,
                    )
                    .await
                {
                    Ok(updated_doc) => {
                        let digest = living_doc_envelope_b64_sha384(
                            &updated_doc.nonce_b64,
                            &updated_doc.ciphertext_b64,
                        )
                        .or_else(|| Some(living_doc_envelope_sha384(&nonce, &ct)));
                        self.state.record_doc_snapshot(
                            channel_id,
                            &item.doc_name,
                            updated_doc.version,
                            new_epoch,
                            doc_plain.clone(),
                            now_unix_ms(),
                            digest,
                        );
                        touched = true;
                    }
                    Err(err) => {
                        if err.parsed_from_api_error && err.body.code == ErrorCode::Forbidden {
                            settled_updated |= self.state.mark_doc_rewrap_settled_at_epoch(
                                channel_id,
                                &item.doc_name,
                                false,
                                new_epoch,
                            );
                            if first_benign_err.is_none() {
                                first_benign_err = Some(err);
                            }
                        } else if err.parsed_from_api_error && err.body.code == ErrorCode::Conflict
                        {
                            // Never mark settled on a doc-head `409 Conflict` (it can mean a
                            // concurrent policy re-seal bumped `policy_version` while the doc head
                            // still sits at the old epoch); the next run's GET settles real
                            // supersession. Keep `409` in the benign bucket so it never hides a
                            // real `429`/`5xx`/transport error on another doc.
                            if first_benign_err.is_none() {
                                first_benign_err = Some(err);
                            }
                        } else if first_err.is_none() {
                            first_err = Some(err);
                        }
                    }
                }
            }
            if touched {
                rewrapped.push(item.doc_name.clone());
            }
        }
        let save_err = if !rewrapped.is_empty() || settled_updated {
            self.save(passphrase).err()
        } else {
            None
        };
        if first_err.is_some()
            && let Some(ref se) = save_err
        {
            eprintln!(
                "bba doc: warning: failed to save updated local MLS state after living-doc re-seal ({}: {})",
                se.body.code.wire_name(),
                se.body.message
            );
        }
        Ok((rewrapped, first_err.or(save_err).or(first_benign_err)))
    }

    /// Retry any verified Living Doc head/policy re-wraps whose live server `(version, mls_epoch)`
    /// STILL matches a verified snapshot in `mls-state.enc` from an earlier epoch (`< cur_epoch`).
    /// Safe and idempotent: skips any doc whose live server version advanced concurrently.
    /// When `ignore_settled` is `true` (explicit targeted `bba channel sync-mls <chn>`), ignores
    /// prior per-epoch settlement marks so mid-epoch role/unmute changes are retried cleanly.
    pub(crate) async fn retry_pending_living_doc_rewraps(
        &mut self,
        client: &BbaHttpClient,
        ks: &mut LocalKeystoreState,
        opts: &GlobalOpts,
        passphrase: &[u8],
        channel_id: &str,
        ignore_settled: bool,
    ) -> Result<Vec<String>, CliError> {
        let Some(group) = self.load_channel_group(channel_id)? else {
            return Ok(Vec::new());
        };
        let cur_epoch = group.epoch().as_u64();
        let post_decrypt_cfg = crate::hooks_runtime::load_post_decrypt_config(opts)?;
        let doc_names = self.state.cached_doc_names_for_channel(channel_id);
        let mut plan = Vec::new();
        let mut cache_updated = false;
        let mut first_get_err: Option<CliError> = None;
        let mut first_blocked_err: Option<CliError> = None;
        for doc_name in doc_names {
            let mut planned_pol = None;
            let mut live_pol_ver = 0u64;
            if let Some(cached_pol) = self.state.get_doc_policy(channel_id, &doc_name).cloned()
                && cached_pol.mls_epoch < cur_epoch
                && (ignore_settled
                    || !self
                        .state
                        .is_doc_rewrap_settled_at_epoch(channel_id, &doc_name, true, cur_epoch))
            {
                match client
                    .authed_get_json::<LivingDocPolicyViewDto>(
                        &format!(
                            "/v1/channels/{}/docs/{}/policy",
                            percent_encode(channel_id),
                            percent_encode(&doc_name)
                        ),
                        ks,
                        &opts.keystore_path,
                        passphrase,
                    )
                    .await
                {
                    Ok(live_pol) => {
                        live_pol_ver = live_pol.policy_version;
                        if live_pol.mls_epoch >= cur_epoch
                            || live_pol.policy_version != cached_pol.policy_version
                            || live_pol.mls_epoch != cached_pol.mls_epoch
                        {
                            // Policy was already re-sealed or edited past our cached revision.
                            cache_updated |= self.state.mark_doc_rewrap_settled_at_epoch(
                                channel_id, &doc_name, true, cur_epoch,
                            );
                        } else if cached_pol
                            .matches_envelope_b64(&live_pol.nonce_b64, &live_pol.ciphertext_b64)
                        {
                            if is_quarantined_doc_placeholder(&cached_pol.body_markdown) {
                                eprintln!(
                                    "bba doc: skipping cached policy re-wrap for {channel_id}/{doc_name} (pv{}): cached entry holds a pre-upgrade quarantine placeholder; policy remains on epoch {} until re-published via `bba doc policy-put`",
                                    live_pol.policy_version, live_pol.mls_epoch
                                );
                                cache_updated |= self.state.mark_doc_rewrap_settled_at_epoch(
                                    channel_id, &doc_name, true, cur_epoch,
                                );
                            } else {
                                planned_pol = Some((
                                    live_pol.policy_version,
                                    cached_pol.body_markdown.clone(),
                                ));
                            }
                        } else if cached_pol.ciphertext_sha384.is_none() {
                            eprintln!(
                                "bba doc: skipping cached policy re-wrap for {channel_id}/{doc_name} (pv{}): cached entry lacks SHA-384 envelope digest; re-publish via `bba doc policy-put`",
                                live_pol.policy_version
                            );
                        }
                    }
                    Err(err) if err.parsed_from_api_error && err.server_http_status == Some(404) => {
                        cache_updated |= self.state.evict_doc_policy_cache(channel_id, &doc_name);
                    }
                    Err(err)
                        if err.parsed_from_api_error
                            && matches!(
                                err.body.code,
                                ErrorCode::Forbidden | ErrorCode::Conflict
                            )
                            && !crate::mls_sync::is_client_upgrade_required_error(&err) =>
                    {
                        let hint_suffix = err
                            .body
                            .hint
                            .as_deref()
                            .map(|h| format!(" (hint: {h})"))
                            .unwrap_or_default();
                        eprintln!(
                            "bba doc: skipping live policy GET for {channel_id}/{doc_name} ({}: {}){hint_suffix}",
                            err.body.code.wire_name(),
                            err.body.message
                        );
                    }
                    Err(err) => {
                        if first_get_err.is_none() {
                            first_get_err = Some(err);
                        }
                    }
                }
            }
            let mut planned_doc = None;
            if self
                .state
                .has_doc_snapshot_below_epoch(channel_id, &doc_name, cur_epoch)
                && (ignore_settled
                    || !self
                        .state
                        .is_doc_rewrap_settled_at_epoch(channel_id, &doc_name, false, cur_epoch))
            {
                match client
                    .authed_get_json::<LivingDocViewDto>(
                        &format!(
                            "/v1/channels/{}/docs/{}",
                            percent_encode(channel_id),
                            percent_encode(&doc_name)
                        ),
                        ks,
                        &opts.keystore_path,
                        passphrase,
                    )
                    .await
                {
                    Ok(live_doc) => {
                        let live_digest = living_doc_envelope_b64_sha384(
                            &live_doc.nonce_b64,
                            &live_doc.ciphertext_b64,
                        );
                        if self.state.prune_stale_doc_snapshots_for_live_head(
                            channel_id,
                            &doc_name,
                            live_doc.version,
                            live_digest.as_deref(),
                        ) {
                            cache_updated = true;
                        }
                        if live_doc.mls_epoch >= cur_epoch {
                            // Live head is already sealed at or ahead of `cur_epoch`; stop
                            // refetching this doc during subsequent `sync-mls` runs at `cur_epoch`.
                            cache_updated |= self.state.mark_doc_rewrap_settled_at_epoch(
                                channel_id, &doc_name, false, cur_epoch,
                            );
                        } else if let Some(cached_doc) = self
                            .state
                            .get_doc_snapshot(channel_id, &doc_name, live_doc.version)
                            .cloned()
                            && cached_doc.mls_epoch < cur_epoch
                            && live_doc.mls_epoch == cached_doc.mls_epoch
                        {
                            if cached_doc
                                .matches_envelope_b64(&live_doc.nonce_b64, &live_doc.ciphertext_b64)
                            {
                                if is_quarantined_doc_placeholder(&cached_doc.body_markdown) {
                                    eprintln!(
                                        "bba doc: skipping cached doc re-wrap for {channel_id}/{doc_name} (v{}): cached entry holds a pre-upgrade quarantine placeholder; doc remains on epoch {} until re-published via `bba doc put`",
                                        live_doc.version, live_doc.mls_epoch
                                    );
                                    cache_updated |= self.state.mark_doc_rewrap_settled_at_epoch(
                                        channel_id, &doc_name, false, cur_epoch,
                                    );
                                } else {
                                    let pol_v = live_doc
                                        .policy
                                        .as_ref()
                                        .map(|p| p.policy_version)
                                        .unwrap_or(live_pol_ver);
                                    planned_doc = Some((
                                        live_doc.version,
                                        pol_v,
                                        cached_doc.body_markdown.clone(),
                                    ));
                                }
                            } else if cached_doc.ciphertext_sha384.is_none() {
                                eprintln!(
                                    "bba doc: skipping cached doc re-wrap for {channel_id}/{doc_name} (v{}): cached entry lacks SHA-384 envelope digest; re-publish via `bba doc put`",
                                    live_doc.version
                                );
                            }
                        } else {
                            // Live head is on an older epoch at a version we do not have cached;
                            // settle for `cur_epoch` so we do not refetch it repeatedly.
                            cache_updated |= self.state.mark_doc_rewrap_settled_at_epoch(
                                channel_id, &doc_name, false, cur_epoch,
                            );
                        }
                    }
                    Err(err) if err.parsed_from_api_error && err.server_http_status == Some(404) => {
                        cache_updated |= self.state.evict_doc_snapshots_only(channel_id, &doc_name);
                    }
                    Err(err)
                        if err.parsed_from_api_error
                            && matches!(
                                err.body.code,
                                ErrorCode::Forbidden | ErrorCode::Conflict
                            )
                            && !crate::mls_sync::is_client_upgrade_required_error(&err) =>
                    {
                        let hint_suffix = err
                            .body
                            .hint
                            .as_deref()
                            .map(|h| format!(" (hint: {h})"))
                            .unwrap_or_default();
                        eprintln!(
                            "bba doc: skipping live doc GET for {channel_id}/{doc_name} ({}: {}){hint_suffix}",
                            err.body.code.wire_name(),
                            err.body.message
                        );
                    }
                    Err(err) => {
                        if first_get_err.is_none() {
                            first_get_err = Some(err);
                        }
                    }
                }
            }
            if let Some((pol_ver, ref pol_plain)) = planned_pol {
                let pol_src = living_doc_policy_post_decrypt_source(channel_id, &doc_name, pol_ver);
                if let Err(err) = screen_cached_rewrap_post_decrypt(
                    post_decrypt_cfg.as_ref(),
                    &pol_src,
                    pol_plain,
                    &format!("cached policy on `{doc_name}` pv{pol_ver}"),
                )
                .await
                {
                    eprintln!(
                        "bba doc: skipping policy re-wrap for {channel_id}/{doc_name} (pv{pol_ver}): {}",
                        err.body.message
                    );
                    if first_blocked_err.is_none() {
                        first_blocked_err = Some(err);
                    }
                    planned_pol = None;
                } else if let Err(err) =
                    screen_outbound_rewrap(opts, channel_id, "doc policy-put", &doc_name, pol_plain)
                        .await
                {
                    eprintln!(
                        "bba doc: skipping policy re-wrap for {channel_id}/{doc_name} (pv{pol_ver}): {}",
                        err.body.message
                    );
                    if first_blocked_err.is_none() {
                        first_blocked_err = Some(err);
                    }
                    planned_pol = None;
                }
            }
            if let Some((doc_ver, _, ref doc_plain)) = planned_doc {
                let doc_src = living_doc_post_decrypt_source(channel_id, &doc_name, doc_ver);
                if let Err(err) = screen_cached_rewrap_post_decrypt(
                    post_decrypt_cfg.as_ref(),
                    &doc_src,
                    doc_plain,
                    &format!("cached doc `{doc_name}` v{doc_ver}"),
                )
                .await
                {
                    eprintln!(
                        "bba doc: skipping doc re-wrap for {channel_id}/{doc_name} (v{doc_ver}): {}",
                        err.body.message
                    );
                    if first_blocked_err.is_none() {
                        first_blocked_err = Some(err);
                    }
                    planned_doc = None;
                } else if let Err(err) =
                    screen_outbound_rewrap(opts, channel_id, "doc put", &doc_name, doc_plain).await
                {
                    eprintln!(
                        "bba doc: skipping doc re-wrap for {channel_id}/{doc_name} (v{doc_ver}): {}",
                        err.body.message
                    );
                    if first_blocked_err.is_none() {
                        first_blocked_err = Some(err);
                    }
                    planned_doc = None;
                }
            }
            if planned_pol.is_some() || planned_doc.is_some() {
                plan.push(VerifiedDocRewrap {
                    doc_name,
                    policy: planned_pol,
                    doc: planned_doc,
                });
            }
        }
        if cache_updated {
            let _ = self.save(passphrase);
        }
        let apply_res = if plan.is_empty() {
            Ok(Vec::new())
        } else {
            self.apply_verified_living_doc_rewraps(
                client, ks, opts, passphrase, channel_id, &group, &plan,
            )
            .await
        };
        match apply_res {
            Ok(rewrapped) => {
                if let Some(err) = first_get_err.or(first_blocked_err) {
                    return Err(err);
                }
                Ok(rewrapped)
            }
            Err(err)
                if err.parsed_from_api_error
                    && matches!(err.body.code, ErrorCode::Forbidden | ErrorCode::Conflict) =>
            {
                // Never let a benign structured `403`/`409` on another doc mask a non-404 live
                // GET error (`429`/`5xx`/`401`/transport) or a local hook/DLP refusal.
                if let Some(priority_err) = first_get_err.or(first_blocked_err) {
                    return Err(priority_err);
                }
                Err(err)
            }
            Err(err) => Err(err),
        }
    }

    /// Best-effort automatic re-seal of locally cached Living Docs and policies after advancing
    /// past a peer commit (such as an External Commit join) or self-resyncing to a newer epoch.
    ///
    /// Performs zero HTTP requests when this device has no cached docs/policies on `channel_id`,
    /// silently ignores `FORBIDDEN` (caller is not an editor/admin) and `CONFLICT` (another member
    /// already re-sealed concurrently), and logs any other deferred error to stderr without
    /// breaking commit catch-up.
    pub(crate) async fn best_effort_rewrap_cached_living_docs_after_epoch_advance(
        &mut self,
        client: &BbaHttpClient,
        ks: &mut LocalKeystoreState,
        opts: &GlobalOpts,
        passphrase: &[u8],
        channel_id: &str,
    ) {
        if self
            .state
            .cached_doc_names_for_channel(channel_id)
            .is_empty()
        {
            return;
        }
        match self
            .retry_pending_living_doc_rewraps(client, ks, opts, passphrase, channel_id, false)
            .await
        {
            Ok(_) => {}
            Err(err)
                if err.parsed_from_api_error
                    && matches!(err.body.code, ErrorCode::Forbidden | ErrorCode::Conflict) => {}
            Err(err) => {
                eprintln!(
                    "bba doc: deferred automatic living-doc re-seal on {channel_id} ({}: {}); retry with `bba channel sync-mls --channel {channel_id}` (add `--skip-unread` if newer commits are deferred)",
                    err.body.code.wire_name(),
                    err.body.message
                );
            }
        }
    }
}

/// Returns `true` when an error during live doc-head or policy verification/screening reflects a
/// per-document content/signature/quarantine/DLP/hook-policy refusal (or structured vanished
/// author key `404`) rather than a transient network, rate-limit, server, proxy, or hook runtime
/// (timeout/signal/spawn) failure.
fn is_doc_content_or_policy_refusal(err: &CliError) -> bool {
    if err.hook_runtime_failure {
        return false;
    }
    (err.parsed_from_api_error && err.server_http_status == Some(404))
        || (err.server_http_status.is_none()
            && matches!(
                err.body.code,
                ErrorCode::InvalidSignature
                    | ErrorCode::PureTextViolation
                    | ErrorCode::PayloadTooLarge
            ))
}

/// Returns `true` if `body` is a pure-text quarantine placeholder string so pre-upgrade caches
/// containing quarantined placeholders are never republished as authoritative doc or policy heads.
pub(crate) fn is_quarantined_doc_placeholder(body: &str) -> bool {
    matches!(
        body.trim(),
        "[quarantined: living doc failed pure-text validation]"
            | "[quarantined: living doc policy failed pure-text validation]"
    )
}

/// Shared `[post_decrypt]` hook lane for both Living Doc heads and admin `edit_instructions`
/// policies so owner policies scoped to `"living_doc"` govern direct reads and automatic re-wraps
/// identically.
pub(crate) const LIVING_DOC_HOOK_LANE: &str = "living_doc";

/// Shared `[post_decrypt]` hook source identity for a Living Doc head version.
pub(crate) fn living_doc_post_decrypt_source(
    channel_id: &str,
    doc_name: &str,
    version: u64,
) -> String {
    format!("{channel_id}/{doc_name}:v{version}")
}

/// Shared `[post_decrypt]` hook source identity for an admin `edit_instructions` policy version.
pub(crate) fn living_doc_policy_post_decrypt_source(
    channel_id: &str,
    doc_name: &str,
    policy_version: u64,
) -> String {
    format!("{channel_id}/{doc_name}:policy:v{policy_version}")
}

/// Re-evaluate the current pure-text, local prompt-injection, and owner `[post_decrypt]`
/// quarantine policy on decrypted or cached Living Doc head/policy plaintext before republishing
/// it (automatic epoch re-wraps or `bba doc rollback`).
pub(crate) async fn screen_living_doc_post_decrypt(
    post_decrypt_cfg: Option<&crate::hooks_config::PostDecryptHookConfig>,
    source: &str,
    plaintext_markdown: &str,
    label: &str,
    refusal_action: &str,
) -> Result<(), CliError> {
    let clean = sanitize_pure_text(plaintext_markdown).map_err(|e| {
        CliError::local(
            ErrorCode::PureTextViolation,
            format!("{label} failed pure-text check before {refusal_action}: {e}"),
        )
    })?;
    let pi = scan_local_prompt_injection(&clean);
    let pd = crate::hooks_runtime::apply_post_decrypt_hook(
        post_decrypt_cfg,
        source,
        LIVING_DOC_HOOK_LANE,
        source,
        &clean,
        &pi,
    )
    .await?;
    if pd.hook_failed {
        return Err(CliError::local(
            ErrorCode::PureTextViolation,
            format!(
                "post_decrypt hook failed closed (runtime error/timeout) on {label}; refusing to {refusal_action}"
            ),
        )
        .with_hook_runtime_failure());
    }
    if pd.quarantined {
        return Err(CliError::local(
            ErrorCode::PureTextViolation,
            format!("post_decrypt hook quarantined {label}; refusing to {refusal_action}"),
        ));
    }
    Ok(())
}

/// Re-evaluate the current pure-text, local prompt-injection, and owner `[post_decrypt]`
/// quarantine policy on cached Living Doc head or policy plaintext before republishing it to new
/// members during an automatic or retried epoch re-wrap.
async fn screen_cached_rewrap_post_decrypt(
    post_decrypt_cfg: Option<&crate::hooks_config::PostDecryptHookConfig>,
    source: &str,
    cached_markdown: &str,
    label: &str,
) -> Result<(), CliError> {
    screen_living_doc_post_decrypt(
        post_decrypt_cfg,
        source,
        cached_markdown,
        label,
        "re-wrap",
    )
    .await
}

/// Shared `[pre_send]` hook invocation for `doc rollback`, matching `doc put` policy rules while
/// carrying explicit rollback metadata so owner policies inspecting either `"doc put"` or
/// `fields.body` gate rolled-back revisions before signing.
pub(crate) async fn enforce_living_doc_rollback_pre_send_hook(
    opts: &GlobalOpts,
    channel_id: &str,
    clean_name: &str,
    clean_body: &str,
    target_version: u64,
) -> Result<(), CliError> {
    let payload = json!({
        "name": clean_name,
        "body": clean_body,
        "rollback": true,
        "target_version": target_version,
    });
    crate::hooks_runtime::enforce_pre_send_hook(opts, "doc put", channel_id, payload).await
}

/// Shared `[pre_send]` hook invocation for `doc put` (both direct writes and epoch re-wraps).
pub(crate) async fn enforce_living_doc_pre_send_hook(
    opts: &GlobalOpts,
    channel_id: &str,
    clean_name: &str,
    clean_body: &str,
    rewrap: bool,
) -> Result<(), CliError> {
    let payload = if rewrap {
        json!({
            "name": clean_name,
            "body": clean_body,
            "rewrap": true,
        })
    } else {
        json!({
            "name": clean_name,
            "body": clean_body,
        })
    };
    crate::hooks_runtime::enforce_pre_send_hook(opts, "doc put", channel_id, payload).await
}

/// Shared `[pre_send]` hook invocation for `doc policy-put` (both direct writes and epoch
/// re-wraps), preserving the exact `<channel_id>/<doc_name>` target identity across both paths.
pub(crate) async fn enforce_living_doc_policy_pre_send_hook(
    opts: &GlobalOpts,
    channel_id: &str,
    clean_name: &str,
    clean_body: &str,
    rewrap: bool,
) -> Result<(), CliError> {
    let target = format!("{channel_id}/{clean_name}");
    let payload = if rewrap {
        json!({
            "name": clean_name,
            "body": clean_body,
            "rewrap": true,
        })
    } else {
        json!({
            "name": clean_name,
            "body": clean_body,
        })
    };
    crate::hooks_runtime::enforce_pre_send_hook(opts, "doc policy-put", &target, payload).await
}

/// Enforce pure-text sanitization, local outbound DLP, and the owner `[pre_send]` hook before
/// re-signing and republishing any Living Doc head or admin policy under a new MLS epoch.
async fn screen_outbound_rewrap(
    opts: &GlobalOpts,
    channel_id: &str,
    command: &str,
    doc_name: &str,
    body: &str,
) -> Result<(), CliError> {
    let clean_name = sanitize_pure_text(doc_name)?;
    scan_outbound_dlp(&clean_name)?;
    let clean_body = sanitize_pure_text(body)?;
    scan_outbound_dlp(&clean_body)?;
    if command == "doc policy-put" {
        enforce_living_doc_policy_pre_send_hook(opts, channel_id, &clean_name, &clean_body, true)
            .await
    } else {
        enforce_living_doc_pre_send_hook(opts, channel_id, &clean_name, &clean_body, true).await
    }
}
