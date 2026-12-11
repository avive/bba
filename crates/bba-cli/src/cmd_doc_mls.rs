//! Stateful `MLS-Exporter` Living Doc key derivation and forward-secret cross-epoch
//! `bba doc rollback` backed by encrypted `~/.bba/mls-state.enc`.

use crate::client::{BbaHttpClient, CliError, percent_encode};
use crate::keystore::{LocalKeystoreState, decode_hex_32_zeroizing, read_key_hex_file};
use crate::mls_sync::{MlsSession, now_unix_ms};
use crate::{GlobalOpts, bad_input, keystore_err};
use bba_crypto::{
    PROTOCOL_VERSION, aes256_gcm_open, aes256_gcm_seal, canonical_living_doc_rollback_bytes,
    living_doc_aead_aad,
};
use bba_proto::{
    CipherSuiteId, ErrorCode, LivingDocViewDto, RollbackLivingDocRequestDto, b64_decode, b64_encode,
};
use bba_safety::{sanitize_pure_text, scan_outbound_dlp};
use std::path::Path;
use zeroize::Zeroizing;

/// Resolved 32-byte Living Doc AES-256-GCM key, authoritative `mls_epoch`, and optional
/// locked [`MlsSession`] when the key was derived via `MLS-Exporter` from `mls-state.enc`.
pub(crate) struct ResolvedDocKey {
    pub key: Zeroizing<[u8; 32]>,
    pub mls_epoch: u64,
    pub session: Option<MlsSession>,
}

/// Resolve the 32-byte Living Doc key either from explicit `--key-file` / `BBA_DOC_KEY_FILE` /
/// `BBA_DOC_KEY_HEX` OR automatically via RFC 9420 `MLS-Exporter("bba-living-doc-v1", "{chn}:{doc}", 32)`
/// from encrypted `~/.bba/mls-state.enc`.
#[allow(
    clippy::too_many_arguments,
    reason = "resolves explicit key file/env or stateful MLS-Exporter key with optional bootstrap"
)]
pub(crate) async fn resolve_doc_key_and_session(
    opts: &GlobalOpts,
    client: &BbaHttpClient,
    ks: &mut LocalKeystoreState,
    passphrase: &[u8],
    channel: &str,
    channel_raw: u64,
    doc_name: &str,
    key_file: Option<&Path>,
    explicit_epoch: Option<u64>,
    allow_bootstrap: bool,
) -> Result<ResolvedDocKey, CliError> {
    if let Some(kf) = key_file {
        let key = read_key_hex_file(kf, "doc key file").map_err(bad_input)?;
        return Ok(ResolvedDocKey {
            key,
            mls_epoch: explicit_epoch.unwrap_or(0),
            session: None,
        });
    }
    if let Ok(path) = std::env::var("BBA_DOC_KEY_FILE")
        && !path.trim().is_empty()
    {
        let key = read_key_hex_file(Path::new(&path), "BBA_DOC_KEY_FILE").map_err(bad_input)?;
        return Ok(ResolvedDocKey {
            key,
            mls_epoch: explicit_epoch.unwrap_or(0),
            session: None,
        });
    }
    if let Ok(hex) = std::env::var("BBA_DOC_KEY_HEX")
        && !hex.trim().is_empty()
    {
        let key = decode_hex_32_zeroizing(&hex, "BBA_DOC_KEY_HEX").map_err(bad_input)?;
        return Ok(ResolvedDocKey {
            key,
            mls_epoch: explicit_epoch.unwrap_or(0),
            session: None,
        });
    }

    // No explicit key file/env provided: derive via `MLS-Exporter` from `~/.bba/mls-state.enc`!
    let mut session = MlsSession::open(opts, ks, passphrase)?;
    let (group, _rep) = session
        .ensure_channel_group(
            client,
            ks,
            opts,
            passphrase,
            channel,
            None,
            allow_bootstrap,
            true,
        )
        .await?;
    let derived = session
        .mls
        .derive_living_doc_key(&group, channel_raw, doc_name)
        .map_err(|e| CliError::local(ErrorCode::InternalError, e.to_string()))?;
    let cur_epoch = explicit_epoch.unwrap_or_else(|| group.epoch().as_u64());
    Ok(ResolvedDocKey {
        key: Zeroizing::new(derived),
        mls_epoch: cur_epoch,
        session: Some(session),
    })
}

/// Execute `bba doc rollback`: recovers target snapshot plaintext from the bounded local
/// `mls-state.enc` rollback cache (supporting forward-secret cross-epoch rollback after kicking a
/// member without retaining historical epoch keys) or same-epoch server history, re-seals under
/// the current epoch's `MLS-Exporter` key, signs `bba-living-doc-rollback-v1`, and submits
/// `POST /v1/channels/{chn}/docs/{doc}/rollback`.
#[allow(
    clippy::too_many_arguments,
    reason = "executes forward-secret cross-epoch rollback using local snapshot cache or same-epoch history"
)]
pub(crate) async fn execute_doc_rollback(
    opts: &GlobalOpts,
    client: &BbaHttpClient,
    ks: &mut LocalKeystoreState,
    passphrase: &[u8],
    channel: &str,
    channel_raw: u64,
    doc_name: &str,
    target_version: u64,
    explicit_expected_version: Option<u64>,
    explicit_policy_version: Option<u64>,
    mut resolved: ResolvedDocKey,
) -> Result<(), CliError> {
    let clean_name = sanitize_pure_text(doc_name)?;
    scan_outbound_dlp(&clean_name)?;
    if target_version == 0 {
        return Err(bad_input("--to-version must be >= 1"));
    }

    let (expected_version, policy_version) = match explicit_expected_version {
        Some(ev) => (ev, explicit_policy_version.unwrap_or(0)),
        None => {
            let cur: LivingDocViewDto = client
                .authed_get_json(
                    &format!(
                        "/v1/channels/{}/docs/{}",
                        percent_encode(channel),
                        percent_encode(&clean_name)
                    ),
                    ks,
                    &opts.keystore_path,
                    passphrase,
                )
                .await?;
            let pv = explicit_policy_version
                .unwrap_or_else(|| cur.policy.as_ref().map(|p| p.policy_version).unwrap_or(0));
            (cur.version, pv)
        }
    };
    if target_version > expected_version {
        return Err(bad_input(format!(
            "--to-version {target_version} cannot exceed current version {expected_version}"
        )));
    }

    // 1. Prefer locally cached forward-secret snapshot in `mls-state.enc` (works across epochs!).
    let cached_plain: Option<String> = resolved
        .session
        .as_ref()
        .and_then(|s| {
            s.state
                .get_doc_snapshot(channel, &clean_name, target_version)
        })
        .map(|snap| snap.body_markdown.clone());

    // 2. Fall back to same-epoch server history if not in local cache.
    let target_plain = match cached_plain {
        Some(p) => p,
        None => {
            let history: Vec<LivingDocViewDto> = client
                .authed_get_json(
                    &format!(
                        "/v1/channels/{}/docs/{}/history?limit=51",
                        percent_encode(channel),
                        percent_encode(&clean_name)
                    ),
                    ks,
                    &opts.keystore_path,
                    passphrase,
                )
                .await?;
            let found = history
                .into_iter()
                .find(|rev| rev.version == target_version)
                .ok_or_else(|| {
                    CliError::local(
                        ErrorCode::NotFound,
                        format!(
                            "version {target_version} of `{channel}/{clean_name}` not found in local rollback cache or server history"
                        ),
                    )
                })?;
            if found.mls_epoch != resolved.mls_epoch {
                return Err(CliError::local(
                    ErrorCode::NotFound,
                    format!(
                        "version {target_version} was encrypted at historical epoch {} (current epoch {}) and is not cached in local mls-state.enc; historical MLS epoch keys are never retained",
                        found.mls_epoch, resolved.mls_epoch
                    ),
                ));
            }
            let nonce_vec = b64_decode(&found.nonce_b64)
                .map_err(|e| CliError::local(ErrorCode::InternalError, e.to_string()))?;
            let nonce: [u8; 12] = nonce_vec
                .try_into()
                .map_err(|_| CliError::local(ErrorCode::InternalError, "invalid nonce length"))?;
            let ct = b64_decode(&found.ciphertext_b64)
                .map_err(|e| CliError::local(ErrorCode::InternalError, e.to_string()))?;
            let aad = living_doc_aead_aad(channel_raw, &clean_name, found.version, found.mls_epoch);
            let plain_bytes = aes256_gcm_open(&resolved.key, &nonce, &aad, &ct).map_err(|e| {
                CliError::local(
                    ErrorCode::InvalidInput,
                    format!("failed to decrypt same-epoch history version {target_version}: {e}"),
                )
            })?;
            String::from_utf8(plain_bytes).map_err(|_| {
                CliError::local(
                    ErrorCode::PureTextViolation,
                    "decrypted history version is not valid UTF-8",
                )
            })?
        }
    };

    let post_decrypt_cfg = crate::hooks_runtime::load_post_decrypt_config(opts)?;
    let doc_src =
        crate::mls_doc_rewrap::living_doc_post_decrypt_source(channel, &clean_name, target_version);
    crate::mls_doc_rewrap::screen_living_doc_post_decrypt(
        post_decrypt_cfg.as_ref(),
        &doc_src,
        &target_plain,
        &format!("living doc `{channel}/{clean_name}` v{target_version}"),
        "roll back",
    )
    .await?;

    let clean_body = sanitize_pure_text(&target_plain)?;
    scan_outbound_dlp(&clean_body)?;
    crate::mls_doc_rewrap::enforce_living_doc_rollback_pre_send_hook(
        opts,
        channel,
        &clean_name,
        &clean_body,
        target_version,
    )
    .await?;

    let next_version = expected_version.saturating_add(1);
    let aad = living_doc_aead_aad(channel_raw, &clean_name, next_version, resolved.mls_epoch);
    let (nonce, ct) = aes256_gcm_seal(&resolved.key, &aad, clean_body.as_bytes())
        .map_err(|e| CliError::local(ErrorCode::InternalError, e.to_string()))?;
    let dev_signer = ks.device_signer().map_err(keystore_err)?;
    let sign_bytes = canonical_living_doc_rollback_bytes(
        PROTOCOL_VERSION,
        CipherSuiteId::MlDsa87,
        channel_raw,
        &clean_name,
        target_version,
        expected_version,
        policy_version,
        resolved.mls_epoch,
        &nonce,
        &ct,
    );
    let sig = dev_signer
        .sign_bytes(&sign_bytes)
        .map_err(|e| CliError::local(ErrorCode::InternalError, e.to_string()))?;
    let req = RollbackLivingDocRequestDto {
        protocol_version: PROTOCOL_VERSION,
        signature_suite: CipherSuiteId::MlDsa87,
        expected_version,
        target_version,
        policy_version,
        mls_epoch: resolved.mls_epoch,
        re_sealed_nonce_b64: b64_encode(&nonce),
        re_sealed_ciphertext_b64: b64_encode(&ct),
        author_signature_b64: b64_encode(&sig),
    };
    let view: LivingDocViewDto = client
        .authed_post_json(
            &format!(
                "/v1/channels/{}/docs/{}/rollback",
                percent_encode(channel),
                percent_encode(&clean_name)
            ),
            &req,
            ks,
            &opts.keystore_path,
            passphrase,
        )
        .await?;

    if let Some(ref mut session) = resolved.session {
        session.state.record_doc_snapshot(
            channel,
            &clean_name,
            view.version,
            view.mls_epoch,
            clean_body,
            now_unix_ms(),
        );
        session.save(passphrase)?;
    }

    println!(
        "{}",
        serde_json::to_string_pretty(&view).unwrap_or_default()
    );
    Ok(())
}
