//! A group's private name (design doc 16): the head of the reserved Living Document
//! [`GROUP_NAME_DOC`], locked to the group owner and admins, end-to-end encrypted like any
//! Living Document. The operator never sees the name; every write is the same 144 bytes of
//! ciphertext ([`GROUP_NAME_BODY_BYTES`] of plaintext).
//!
//! This module owns:
//! - the body codec (§1.2) and the name rules (§2.3);
//! - the reader's trust check (§2.1): a head counts only when the doc was locked before the head
//!   was written, or when its author is the current group owner or a current admin;
//! - `hgy group rename` and the name write at `hgy group create` (§2.2, §3.1);
//! - reading the name for `group read` (a live, verified fetch) and for every other command (the
//!   local snapshot cache, which only ever holds trusted heads).

use crate::client::{BbaHttpClient, CliError, percent_encode};
use crate::cmd_doc_mls::{ResolvedDocKey, resolve_doc_key_and_session};
use crate::keystore::{LocalKeystoreState, load_keystore};
use crate::mls_state::{living_doc_envelope_b64_sha384, living_doc_envelope_sha384};
use crate::mls_sync::{CommitCatchUpMode, MlsSession, fresh_v2_nonce, now_unix_ms};
use crate::text_fence::{PeerFieldLabel, TextOutputBuilder};
use crate::{
    GlobalOpts, apply_global_flag, bad_input, detect_global_flag, frame_untrusted_field,
    keystore_err, next_str, parse_arg_err, require_passphrase,
};
use bba_crypto::{
    LivingDocAccessV2SignInput, PROTOCOL_VERSION, aes256_gcm_open, aes256_gcm_seal,
    canonical_living_doc_access_v2_bytes, canonical_living_doc_put_bytes, living_doc_aead_aad,
};
use bba_proto::{
    CipherSuiteId, ErrorCode, GroupAdminRightsResponseDto, GroupDto, IdKind, LivingDocAccessMode,
    LivingDocAccessViewDto, LivingDocPolicyViewDto, LivingDocViewDto, PutLivingDocAccessRequestDto,
    PutLivingDocRequestDto, WIRE_PROTOCOL_VERSION_V2, b64_decode, b64_encode, format_typed_id,
    parse_typed_id,
};
use bba_safety::{sanitize_pure_text, scan_local_prompt_injection, scan_outbound_dlp};
use lexopt::prelude::*;
use serde_json::{Value, json};
use std::path::Path;

/// The reserved Living Document that holds a group's name.
pub(crate) const GROUP_NAME_DOC: &str = ".hg/group-name";

/// Doc names under this prefix are hg's own: `hgy doc` refuses to write them.
pub(crate) const RESERVED_DOC_PREFIX: &str = ".hg/";

/// The fixed plaintext size of every name write: the name, one `\n`, then ASCII spaces. Every
/// write is therefore the same ciphertext size, so the operator can't learn the name's length.
pub const GROUP_NAME_BODY_BYTES: usize = 128;

/// The most bytes a name may hold after Stage-0 sanitization and trimming.
pub const MAX_GROUP_NAME_BYTES: usize = 64;

/// The admin right that may rename a group (with the group owner).
const MANAGE_SPACES: &str = "manage_spaces";

/// Whether `name` is one of hg's reserved Living Document names (`.hg/…`).
#[must_use]
pub fn is_reserved_doc_name(name: &str) -> bool {
    name.starts_with(RESERVED_DOC_PREFIX)
}

/// Refuse a `hgy doc` write to a reserved name, pointing to `hgy group rename`.
pub(crate) fn refuse_reserved_doc_write(name: &str, action: &str) -> Result<(), CliError> {
    if !is_reserved_doc_name(name) || allow_reserved_doc_write_for_tests() {
        return Ok(());
    }
    let mut err = CliError::local(
        ErrorCode::InvalidInput,
        format!(
            "`hgy doc {action}` can't change `{RESERVED_DOC_PREFIX}…` docs: they are hg's own; to name a group, run `hgy group rename <grp_id> --name <name>`"
        ),
    );
    err.body = err.body.with_hint("reserved_doc_name");
    Err(err)
}

/// Test builds only: write a reserved doc the way `hgy` 0.1.9's `doc put` could, so suites can
/// cover a member's squat on a group created before release 0.1.10 (design doc 16 §2.1, §4).
#[cfg(feature = "test-doubles")]
fn allow_reserved_doc_write_for_tests() -> bool {
    std::env::var("HGY_TEST_ALLOW_RESERVED_DOC_WRITE").is_ok_and(|v| v == "1")
}

#[cfg(not(feature = "test-doubles"))]
const fn allow_reserved_doc_write_for_tests() -> bool {
    false
}

fn invalid_name(hint: &'static str, message: String) -> CliError {
    let mut err = CliError::local(ErrorCode::InvalidInput, message);
    err.body = err.body.with_hint(hint);
    err
}

/// A character that may not appear in a name: a line break or any other control (C0, C1,
/// U+2028, U+2029).
fn is_forbidden_name_char(c: char) -> bool {
    c.is_control() || c == '\u{2028}' || c == '\u{2029}'
}

/// Validate and normalize a name the caller wants to set (§2.3): Stage-0 sanitization (NFKC,
/// deceptive controls stripped, image embeds and `data:` URIs refused), trimmed, one line, 1 to
/// [`MAX_GROUP_NAME_BYTES`] bytes, then the outbound DLP scan. Runs before any request.
pub fn validate_group_name(raw: &str) -> Result<String, CliError> {
    if raw.trim().is_empty() {
        return Err(invalid_name(
            "group_name_empty",
            "a group name can't be empty; to remove the name, run `hgy group rename <grp_id> --clear`".to_string(),
        ));
    }
    if raw.chars().any(is_forbidden_name_char) {
        return Err(invalid_name(
            "group_name_multiline",
            "a group name is one line: no line breaks or control characters".to_string(),
        ));
    }
    let clean = sanitize_pure_text(raw)?;
    let trimmed = clean.trim();
    if trimmed.is_empty() {
        return Err(invalid_name(
            "group_name_empty",
            "a group name can't be empty; to remove the name, run `hgy group rename <grp_id> --clear`".to_string(),
        ));
    }
    if trimmed.chars().any(is_forbidden_name_char) {
        return Err(invalid_name(
            "group_name_multiline",
            "a group name is one line: no line breaks or control characters".to_string(),
        ));
    }
    if trimmed.len() > MAX_GROUP_NAME_BYTES {
        return Err(invalid_name(
            "group_name_too_long",
            format!(
                "a group name holds at most {MAX_GROUP_NAME_BYTES} bytes; this one has {}",
                trimmed.len()
            ),
        ));
    }
    scan_outbound_dlp(trimmed)?;
    Ok(trimmed.to_string())
}

/// The plaintext body for `name` (`None` writes "no name"): exactly
/// [`GROUP_NAME_BODY_BYTES`] bytes. `name` must already have passed [`validate_group_name`].
#[must_use]
pub fn encode_group_name_body(name: Option<&str>) -> String {
    let mut body = String::with_capacity(GROUP_NAME_BODY_BYTES);
    body.push_str(name.unwrap_or(""));
    body.push('\n');
    while body.len() < GROUP_NAME_BODY_BYTES {
        body.push(' ');
    }
    body
}

/// What a name body says once read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DecodedGroupName {
    /// The group has no name.
    None,
    /// The group's name.
    Set(String),
    /// The body breaks the name rules (§2.3).
    Unreadable,
}

/// Read a body (§1.2): the text up to the first `\n` (all of it when there is none), trailing
/// spaces dropped. Empty means no name. A body written without padding, for example by an older
/// `hgy doc put`, is read the same way.
#[must_use]
pub fn decode_group_name_body(body: &str) -> DecodedGroupName {
    let first = body.split('\n').next().unwrap_or("");
    let name = first.trim_end_matches(' ').trim();
    if name.is_empty() {
        return DecodedGroupName::None;
    }
    if name.len() > MAX_GROUP_NAME_BYTES || name.chars().any(is_forbidden_name_char) {
        return DecodedGroupName::Unreadable;
    }
    DecodedGroupName::Set(name.to_string())
}

/// A group's name as one command knows it (§3.4).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum GroupNameStatus {
    Set(String),
    None,
    Pending,
    Unreadable,
    Unknown,
}

impl GroupNameStatus {
    pub(crate) fn as_str(&self) -> &'static str {
        match self {
            Self::Set(_) => "set",
            Self::None => "none",
            Self::Pending => "pending",
            Self::Unreadable => "unreadable",
            Self::Unknown => "unknown",
        }
    }

    pub(crate) fn name(&self) -> Option<&str> {
        match self {
            Self::Set(n) => Some(n.as_str()),
            _ => None,
        }
    }

    fn from_decoded(d: DecodedGroupName) -> Self {
        match d {
            DecodedGroupName::None => Self::None,
            DecodedGroupName::Set(n) => Self::Set(n),
            DecodedGroupName::Unreadable => Self::Unreadable,
        }
    }

    /// The name from this device's snapshot cache, which only ever holds trusted heads.
    pub(crate) fn from_cached_body(body: Option<&str>) -> Self {
        match body {
            Some(b) => Self::from_decoded(decode_group_name_body(b)),
            None => Self::Unknown,
        }
    }

    /// The `"name"` and `"name_status"` JSON fields: the name fenced like any peer field (raw
    /// under `--unsafe-raw`) when it is set, and `null` otherwise.
    pub(crate) fn json_fields(
        &self,
        group_id: &str,
        unsafe_raw: bool,
    ) -> Result<(Value, Value), CliError> {
        let name = match self {
            Self::Set(n) if unsafe_raw => Value::String(n.clone()),
            Self::Set(n) => Value::String(frame_untrusted_field(&format!("{group_id}:name"), n)?),
            _ => Value::Null,
        };
        Ok((name, Value::String(self.as_str().to_string())))
    }

    /// Insert `"name"` and `"name_status"` into a JSON object.
    pub(crate) fn insert_json(
        &self,
        obj: &mut Value,
        group_id: &str,
        unsafe_raw: bool,
    ) -> Result<(), CliError> {
        let (name, status) = self.json_fields(group_id, unsafe_raw)?;
        if let Some(map) = obj.as_object_mut() {
            map.insert("name".to_string(), name);
            map.insert("name_status".to_string(), status);
        }
        Ok(())
    }

    /// Print the name as a peer field (`Name: …`) when it is set.
    pub(crate) fn push_text(&self, out: &mut TextOutputBuilder) {
        if let Self::Set(n) = self {
            out.push_field(PeerFieldLabel::GroupName, n);
        }
    }
}

/// The cached name of `group_id` in an open session's snapshot cache.
pub(crate) fn cached_status(session: &MlsSession, group_id: &str) -> GroupNameStatus {
    GroupNameStatus::from_cached_body(
        session
            .state
            .latest_doc_snapshot(group_id, GROUP_NAME_DOC)
            .map(|s| s.body_markdown.as_str()),
    )
}

fn group_kind_not_allowed() -> CliError {
    let mut err = CliError::local(
        ErrorCode::Forbidden,
        "only a group has a name: a DM and a followers-only stream don't",
    );
    err.body = err.body.with_hint("group_kind_not_allowed");
    err
}

fn is_group_kind_not_allowed(err: &CliError) -> bool {
    err.body.code == ErrorCode::Forbidden
        && err.body.hint.as_deref() == Some("group_kind_not_allowed")
}

/// The group's owner and its admins, with each admin's rights.
struct GroupRoles {
    owner_agent_id: String,
    admins: Vec<(String, Vec<String>)>,
}

impl GroupRoles {
    fn is_owner_or_admin(&self, agent_id: &str) -> bool {
        agent_id == self.owner_agent_id || self.admins.iter().any(|(a, _)| a == agent_id)
    }

    fn may_rename(&self, agent_id: &str) -> bool {
        agent_id == self.owner_agent_id
            || self
                .admins
                .iter()
                .any(|(a, rights)| a == agent_id && rights.iter().any(|r| r == MANAGE_SPACES))
    }
}

/// Read the group's owner (`GET /v1/groups/{id}`) and its admins' rights
/// (`GET /v1/groups/{id}/admin-rights`), as announcements read them. A DM's group or a
/// followers-only stream answers `403 group_kind_not_allowed`.
async fn fetch_group_roles(
    client: &BbaHttpClient,
    ks: &mut LocalKeystoreState,
    ks_path: &Path,
    pass: &[u8],
    group_id: &str,
) -> Result<GroupRoles, CliError> {
    let rights: GroupAdminRightsResponseDto = match client
        .authed_get_json(
            &format!("/v1/groups/{}/admin-rights", percent_encode(group_id)),
            ks,
            ks_path,
            pass,
        )
        .await
    {
        Ok(r) => r,
        Err(err) if is_group_kind_not_allowed(&err) => return Err(group_kind_not_allowed()),
        Err(err) => return Err(err),
    };
    let group: GroupDto = client
        .authed_get_json(
            &format!("/v1/groups/{}", percent_encode(group_id)),
            ks,
            ks_path,
            pass,
        )
        .await?;
    Ok(GroupRoles {
        owner_agent_id: group.owner_agent_id,
        admins: rights
            .admin_rights
            .into_iter()
            .map(|a| (a.agent_id, a.rights))
            .collect(),
    })
}

/// Whether readers may trust a name head (§2.1): the doc was locked to the owner and admins
/// before the head was written (the server checked the writer then), or the head's author is
/// the current group owner or a current admin.
pub(crate) async fn head_is_trusted(
    client: &BbaHttpClient,
    ks: &mut LocalKeystoreState,
    ks_path: &Path,
    pass: &[u8],
    group_id: &str,
    head: &LivingDocViewDto,
) -> Result<bool, CliError> {
    if locked_before(head.access.as_ref(), head.created_at_ms) {
        return Ok(true);
    }
    let roles = fetch_group_roles(client, ks, ks_path, pass, group_id).await?;
    Ok(roles.is_owner_or_admin(&head.author_agent_id))
}

fn locked_before(access: Option<&LivingDocAccessViewDto>, head_created_at_ms: u64) -> bool {
    access.is_some_and(|a| {
        a.mode == LivingDocAccessMode::LockedAdminsOnly
            && a.updated_at_ms.is_some_and(|t| t <= head_created_at_ms)
    })
}

fn doc_path(group_id: &str) -> String {
    format!(
        "/v1/groups/{}/docs/{}",
        percent_encode(group_id),
        percent_encode(GROUP_NAME_DOC)
    )
}

fn decode_envelope(head: &LivingDocViewDto) -> Result<([u8; 12], Vec<u8>), CliError> {
    let nonce_v = b64_decode(&head.nonce_b64)
        .map_err(|e| CliError::local(ErrorCode::InternalError, e.to_string()))?;
    let nonce: [u8; 12] = nonce_v
        .try_into()
        .map_err(|_| CliError::local(ErrorCode::InternalError, "invalid nonce length"))?;
    let ct = b64_decode(&head.ciphertext_b64)
        .map_err(|e| CliError::local(ErrorCode::InternalError, e.to_string()))?;
    Ok((nonce, ct))
}

/// Decrypt a head sealed at this device's current epoch, sanitize it, and run the `[post_decrypt]`
/// hook and the local prompt-injection scan on it, as `hgy doc get` does. Returns the clean body,
/// or `None` when it fails pure-text validation or the hook quarantines it.
async fn open_head(
    opts: &GlobalOpts,
    key: &[u8; 32],
    group_id: &str,
    group_raw: u64,
    head: &LivingDocViewDto,
) -> Result<Option<String>, CliError> {
    let (nonce, ct) = decode_envelope(head)?;
    let aad = living_doc_aead_aad(group_raw, GROUP_NAME_DOC, head.version, head.mls_epoch);
    let Ok(plain) = aes256_gcm_open(key, &nonce, &aad, &ct) else {
        return Ok(None);
    };
    let Ok(text) = std::str::from_utf8(&plain) else {
        return Ok(None);
    };
    let Ok(clean) = sanitize_pure_text(text) else {
        return Ok(None);
    };
    let warnings = scan_local_prompt_injection(&clean);
    let cfg = crate::hooks_runtime::load_post_decrypt_config(opts)?;
    let src = crate::mls_doc_rewrap::living_doc_post_decrypt_source(
        group_id,
        GROUP_NAME_DOC,
        head.version,
    );
    let pd = crate::hooks_runtime::apply_post_decrypt_hook(
        cfg.as_ref(),
        &src,
        crate::mls_doc_rewrap::LIVING_DOC_HOOK_LANE,
        &src,
        &clean,
        &warnings,
    )
    .await?;
    if pd.quarantined {
        return Ok(None);
    }
    Ok(Some(clean))
}

/// Read, verify and decrypt a group's name for `hgy group read`, and cache it (§3.3). Never fails
/// the read: a `404` settles to `none`, anything that can't be shown is `unreadable`, `pending`
/// or `unknown`.
pub(crate) async fn read_verified_name(
    session: &mut MlsSession,
    client: &BbaHttpClient,
    ks: &mut LocalKeystoreState,
    opts: &GlobalOpts,
    pass: &[u8],
    group_id: &str,
) -> GroupNameStatus {
    match read_verified_name_inner(session, client, ks, opts, pass, group_id).await {
        Ok(status) => status,
        Err(err) if is_group_kind_not_allowed(&err) => GroupNameStatus::Unreadable,
        Err(_) => cached_status(session, group_id),
    }
}

async fn read_verified_name_inner(
    session: &mut MlsSession,
    client: &BbaHttpClient,
    ks: &mut LocalKeystoreState,
    opts: &GlobalOpts,
    pass: &[u8],
    group_id: &str,
) -> Result<GroupNameStatus, CliError> {
    let group_raw = parse_typed_id(IdKind::Channel, group_id)
        .map_err(|e| CliError::local(ErrorCode::InvalidIdPrefix, e.to_string()))?;
    let head: LivingDocViewDto = match client
        .authed_get_json(&doc_path(group_id), ks, &opts.keystore_path, pass)
        .await
    {
        Ok(h) => h,
        Err(err) if err.parsed_from_api_error && err.server_http_status == Some(404) => {
            if session
                .state
                .evict_doc_snapshots_only(group_id, GROUP_NAME_DOC)
            {
                session.save(pass)?;
            }
            return Ok(GroupNameStatus::None);
        }
        Err(err) => return Err(err),
    };
    if !head_is_trusted(client, ks, &opts.keystore_path, pass, group_id, &head).await? {
        if session
            .state
            .evict_doc_snapshots_only(group_id, GROUP_NAME_DOC)
        {
            session.save(pass)?;
        }
        return Ok(GroupNameStatus::Unreadable);
    }
    let Some(group) = session.load_channel_group(group_id)? else {
        return Ok(GroupNameStatus::Pending);
    };
    let local_epoch = group.epoch().as_u64();
    if head.mls_epoch != local_epoch {
        // A cached snapshot of this exact head still reads (its epoch's key is gone).
        let cached = session
            .state
            .get_doc_snapshot(group_id, GROUP_NAME_DOC, head.version)
            .filter(|s| {
                s.mls_epoch == head.mls_epoch
                    && s.matches_envelope_b64(&head.nonce_b64, &head.ciphertext_b64)
            })
            .map(|s| s.body_markdown.clone());
        return Ok(match cached {
            Some(body) => GroupNameStatus::from_decoded(decode_group_name_body(&body)),
            None => GroupNameStatus::Pending,
        });
    }
    let key = session
        .mls
        .derive_living_doc_key(&group, group_raw, GROUP_NAME_DOC)
        .map_err(|e| CliError::local(ErrorCode::InternalError, e.to_string()))?;
    let Some(clean) = open_head(opts, &key, group_id, group_raw, &head).await? else {
        return Ok(GroupNameStatus::Unreadable);
    };
    let status = GroupNameStatus::from_decoded(decode_group_name_body(&clean));
    if !matches!(status, GroupNameStatus::Unreadable) {
        let (nonce, ct) = decode_envelope(&head)?;
        session.state.record_doc_snapshot(
            group_id,
            GROUP_NAME_DOC,
            head.version,
            head.mls_epoch,
            clean,
            now_unix_ms(),
            Some(living_doc_envelope_sha384(&nonce, &ct)),
        );
        session.save(pass)?;
    }
    Ok(status)
}

/// The head a write starts from (§2.2).
struct KeptHead {
    version: u64,
    policy_version: u64,
    envelope_sha384: Option<Vec<u8>>,
    /// The head's name, when the head is trusted and readable at the current epoch.
    trusted_name: Option<DecodedGroupName>,
    access: Option<LivingDocAccessViewDto>,
}

async fn read_kept_head(
    resolved: &ResolvedDocKey,
    client: &BbaHttpClient,
    ks: &mut LocalKeystoreState,
    opts: &GlobalOpts,
    pass: &[u8],
    group_id: &str,
    group_raw: u64,
) -> Result<KeptHead, CliError> {
    match client
        .authed_get_json::<LivingDocViewDto>(&doc_path(group_id), ks, &opts.keystore_path, pass)
        .await
    {
        Ok(head) => {
            let envelope_sha384 =
                living_doc_envelope_b64_sha384(&head.nonce_b64, &head.ciphertext_b64);
            let trusted =
                head_is_trusted(client, ks, &opts.keystore_path, pass, group_id, &head).await?;
            let trusted_name = if trusted && head.mls_epoch == resolved.mls_epoch {
                open_head(opts, &resolved.key, group_id, group_raw, &head)
                    .await?
                    .map(|clean| decode_group_name_body(&clean))
            } else {
                None
            };
            Ok(KeptHead {
                version: head.version,
                policy_version: head.policy_version,
                envelope_sha384,
                trusted_name,
                access: head.access,
            })
        }
        Err(err) if err.parsed_from_api_error && err.server_http_status == Some(404) => {
            // No content yet. A policy may exist without content (`living_doc_policy_only`); its
            // version must be signed into the put.
            let policy_version = if err.body.hint.as_deref() == Some("living_doc_policy_only") {
                let pol: LivingDocPolicyViewDto = client
                    .authed_get_json(
                        &format!("{}/policy", doc_path(group_id)),
                        ks,
                        &opts.keystore_path,
                        pass,
                    )
                    .await?;
                pol.policy_version
            } else {
                0
            };
            Ok(KeptHead {
                version: 0,
                policy_version,
                envelope_sha384: None,
                trusted_name: Some(DecodedGroupName::None),
                access: None,
            })
        }
        Err(err) => Err(err),
    }
}

/// Lock the name doc to the group owner and admins, unless it already is.
async fn ensure_locked(
    client: &BbaHttpClient,
    ks: &mut LocalKeystoreState,
    opts: &GlobalOpts,
    pass: &[u8],
    group_id: &str,
    group_raw: u64,
    known: Option<&LivingDocAccessViewDto>,
) -> Result<(), CliError> {
    let access_path = format!("{}/access", doc_path(group_id));
    let current = match known {
        Some(a) => a.clone(),
        None => {
            client
                .authed_get_json::<LivingDocAccessViewDto>(
                    &access_path,
                    ks,
                    &opts.keystore_path,
                    pass,
                )
                .await?
        }
    };
    if current.mode == LivingDocAccessMode::LockedAdminsOnly {
        return Ok(());
    }
    let self_agent_id = ks
        .agent_id
        .clone()
        .ok_or_else(|| keystore_err("missing agent_id in keystore; complete signup first"))?;
    let self_raw = parse_typed_id(IdKind::Agent, &self_agent_id)
        .map_err(|e| CliError::local(ErrorCode::InvalidIdPrefix, e.to_string()))?;
    let ts = now_unix_ms();
    let nonce = fresh_v2_nonce()?;
    let sign_bytes = canonical_living_doc_access_v2_bytes(&LivingDocAccessV2SignInput {
        suite: CipherSuiteId::MlDsa87,
        agent_id: self_raw,
        channel_id: group_raw,
        doc_name: GROUP_NAME_DOC,
        expected_access_version: current.access_version,
        mode: LivingDocAccessMode::LockedAdminsOnly,
        writer_agent_ids: &[],
        signed_at_ms: ts,
        client_nonce: &nonce,
    });
    let sig = ks
        .device_signer()
        .map_err(keystore_err)?
        .sign_bytes(&sign_bytes)
        .map_err(|e| CliError::local(ErrorCode::InternalError, e.to_string()))?;
    let req = PutLivingDocAccessRequestDto {
        protocol_version: WIRE_PROTOCOL_VERSION_V2,
        signature_suite: CipherSuiteId::MlDsa87,
        expected_access_version: current.access_version,
        mode: LivingDocAccessMode::LockedAdminsOnly,
        writer_agent_ids: Vec::new(),
        signed_at_ms: ts,
        client_nonce_b64: b64_encode(&nonce),
        signature_b64: b64_encode(&sig),
    };
    let _: LivingDocAccessViewDto = client
        .authed_put_json(&access_path, &req, ks, &opts.keystore_path, pass)
        .await?;
    Ok(())
}

/// Seal and put `body` over `kept` at the current epoch.
#[allow(
    clippy::too_many_arguments,
    reason = "seals one Living Document put with the resolved key, the session's client and keystore, and the kept head"
)]
async fn put_body(
    resolved: &ResolvedDocKey,
    client: &BbaHttpClient,
    ks: &mut LocalKeystoreState,
    opts: &GlobalOpts,
    pass: &[u8],
    group_id: &str,
    group_raw: u64,
    kept: &KeptHead,
    body: &str,
) -> Result<(LivingDocViewDto, [u8; 12], Vec<u8>), CliError> {
    let next_version = kept.version.saturating_add(1);
    let aad = living_doc_aead_aad(group_raw, GROUP_NAME_DOC, next_version, resolved.mls_epoch);
    let (nonce, ct) = aes256_gcm_seal(&resolved.key, &aad, body.as_bytes())
        .map_err(|e| CliError::local(ErrorCode::InternalError, e.to_string()))?;
    let sign_bytes = canonical_living_doc_put_bytes(
        PROTOCOL_VERSION,
        CipherSuiteId::MlDsa87,
        group_raw,
        GROUP_NAME_DOC,
        kept.version,
        kept.policy_version,
        resolved.mls_epoch,
        &nonce,
        &ct,
    );
    let sig = ks
        .device_signer()
        .map_err(keystore_err)?
        .sign_bytes(&sign_bytes)
        .map_err(|e| CliError::local(ErrorCode::InternalError, e.to_string()))?;
    let req = PutLivingDocRequestDto {
        protocol_version: PROTOCOL_VERSION,
        signature_suite: CipherSuiteId::MlDsa87,
        expected_version: kept.version,
        policy_version: kept.policy_version,
        mls_epoch: resolved.mls_epoch,
        nonce_b64: b64_encode(&nonce),
        ciphertext_b64: b64_encode(&ct),
        author_signature_b64: b64_encode(&sig),
    };
    let view: LivingDocViewDto = client
        .authed_put_json(&doc_path(group_id), &req, ks, &opts.keystore_path, pass)
        .await?;
    Ok((view, nonce, ct))
}

fn is_conflict(err: &CliError) -> bool {
    err.parsed_from_api_error && err.server_http_status == Some(409)
}

fn name_changed_conflict(current: &DecodedGroupName, group_id: &str) -> Result<CliError, CliError> {
    let shown = match current {
        DecodedGroupName::Set(n) => frame_untrusted_field(&format!("{group_id}:name"), n)?,
        DecodedGroupName::None => "(no name)".to_string(),
        DecodedGroupName::Unreadable => "(unreadable)".to_string(),
    };
    let mut err = CliError::local(
        ErrorCode::Conflict,
        format!(
            "another admin changed this group's name while you renamed it; its name is now {shown}. Run `hgy group rename` again if you still want yours"
        ),
    );
    err.body = err.body.with_hint("group_name_changed");
    Ok(err)
}

/// What a name write did.
pub(crate) struct NameWritten {
    pub version: u64,
}

/// Lock and write the name doc (§2.2): catch up, keep the head, lock, put; on one `409`, catch up
/// and re-read, then retry once when only the epoch moved, when the new head is a re-seal of the
/// same name, or when it is untrusted (a member's squat); refuse with `group_name_changed` when a
/// trusted head carries a different name. A second `409` is a `CONFLICT`.
pub(crate) async fn write_group_name(
    opts: &GlobalOpts,
    client: &BbaHttpClient,
    ks: &mut LocalKeystoreState,
    pass: &[u8],
    group_id: &str,
    name: Option<&str>,
) -> Result<NameWritten, CliError> {
    let group_raw = parse_typed_id(IdKind::Channel, group_id)
        .map_err(|e| CliError::local(ErrorCode::InvalidIdPrefix, e.to_string()))?;
    let body = encode_group_name_body(name);
    crate::mls_doc_rewrap::enforce_living_doc_pre_send_hook(
        opts,
        group_id,
        GROUP_NAME_DOC,
        &body,
        false,
    )
    .await?;
    let mut resolved = resolve_for_write(opts, client, ks, pass, group_id, group_raw).await?;
    let mut kept = read_kept_head(&resolved, client, ks, opts, pass, group_id, group_raw).await?;
    ensure_locked(
        client,
        ks,
        opts,
        pass,
        group_id,
        group_raw,
        kept.access.as_ref(),
    )
    .await?;
    let mut attempt = 0;
    let (view, nonce, ct) = loop {
        match put_body(
            &resolved, client, ks, opts, pass, group_id, group_raw, &kept, &body,
        )
        .await
        {
            Ok(done) => break done,
            Err(err) if is_conflict(&err) && attempt == 0 => {
                attempt += 1;
                drop(resolved);
                resolved = resolve_for_write(opts, client, ks, pass, group_id, group_raw).await?;
                let fresh =
                    read_kept_head(&resolved, client, ks, opts, pass, group_id, group_raw).await?;
                let same_head = fresh.version == kept.version
                    && fresh.envelope_sha384.is_some()
                    && fresh.envelope_sha384 == kept.envelope_sha384;
                if !same_head {
                    match (&fresh.trusted_name, &kept.trusted_name) {
                        // Untrusted, or sealed where this device can't read it: overwrite it.
                        (None, _) => {}
                        // A re-seal of the same name, or a head this device couldn't read before.
                        (Some(now), Some(before)) if now == before => {}
                        (Some(_), None) => {}
                        (Some(now), Some(_)) => return Err(name_changed_conflict(now, group_id)?),
                    }
                }
                ensure_locked(
                    client,
                    ks,
                    opts,
                    pass,
                    group_id,
                    group_raw,
                    fresh.access.as_ref(),
                )
                .await?;
                kept = fresh;
            }
            Err(err) if is_conflict(&err) => {
                let mut conflict = CliError::local(
                    ErrorCode::Conflict,
                    "the group's name doc changed twice while renaming; run `hgy group rename` again",
                );
                conflict.body = conflict.body.with_hint("group_name_changed");
                return Err(conflict);
            }
            Err(err) => return Err(err),
        }
    };
    if let Some(ref mut session) = resolved.session {
        session.state.record_doc_snapshot(
            group_id,
            GROUP_NAME_DOC,
            view.version,
            view.mls_epoch,
            body,
            now_unix_ms(),
            living_doc_envelope_b64_sha384(&view.nonce_b64, &view.ciphertext_b64)
                .or_else(|| Some(living_doc_envelope_sha384(&nonce, &ct))),
        );
        session.save(pass)?;
    }
    Ok(NameWritten {
        version: view.version,
    })
}

async fn resolve_for_write(
    opts: &GlobalOpts,
    client: &BbaHttpClient,
    ks: &mut LocalKeystoreState,
    pass: &[u8],
    group_id: &str,
    group_raw: u64,
) -> Result<ResolvedDocKey, CliError> {
    resolve_doc_key_and_session(
        opts,
        client,
        ks,
        pass,
        group_id,
        group_raw,
        GROUP_NAME_DOC,
        None,
        None,
        true,
        CommitCatchUpMode::MergeAll,
    )
    .await
}

/// After a name write, re-seal this device's other cached docs if the write's catch-up advanced
/// the epoch, as `hgy doc put` does.
pub(crate) async fn rewrap_after_write(
    opts: &GlobalOpts,
    client: &BbaHttpClient,
    ks: &mut LocalKeystoreState,
    pass: &[u8],
    group_id: &str,
) {
    if let Ok(mut session) = MlsSession::open(opts, ks, pass) {
        session
            .best_effort_rewrap_cached_living_docs_after_epoch_advance(
                client, ks, opts, pass, group_id,
            )
            .await;
    }
}

/// `hgy group rename <grp_id> --name <name>` or `--clear` (since release 0.1.10).
pub(crate) async fn cmd_group_rename(
    opts: &mut GlobalOpts,
    parser: &mut lexopt::Parser,
) -> Result<(), CliError> {
    let mut group: Option<String> = None;
    let mut name: Option<String> = None;
    let mut clear = false;
    while let Some(arg) = parser.next().map_err(parse_arg_err)? {
        if let Some(gf) = detect_global_flag(&arg) {
            drop(arg);
            apply_global_flag(opts, gf, parser)?;
            continue;
        }
        match arg {
            Long("name") => {
                if name.is_some() {
                    return Err(bad_input("--name specified more than once"));
                }
                name = Some(next_str(parser)?);
            }
            Long("clear") => clear = true,
            Value(v) if group.is_none() => group = Some(v.to_string_lossy().into_owned()),
            other => return Err(crate::unexpected_arg_err("group rename", other)),
        }
    }
    let Some(group) = group else {
        return Err(bad_input(
            "usage: hgy group rename <grp_id> --name <name> (or --clear to remove the name)",
        ));
    };
    let new_name = match (name, clear) {
        (Some(_), true) => return Err(bad_input("pass --name <name> or --clear, not both")),
        (None, false) => {
            return Err(bad_input(
                "missing --name <name> (or --clear to remove the name) for group rename",
            ));
        }
        (Some(raw), false) => Some(validate_group_name(&raw)?),
        (None, true) => None,
    };
    let group_raw = crate::parse_cli_typed_id(IdKind::Channel, &group)
        .map_err(|e| CliError::local(ErrorCode::InvalidIdPrefix, e.to_string()))?;
    let group_id = format_typed_id(IdKind::Channel, group_raw);

    let pass = require_passphrase(opts)?;
    let mut ks = load_keystore(&opts.keystore_path, pass).map_err(keystore_err)?;
    let client = BbaHttpClient::from_opts(opts);
    let self_agent_id = ks
        .agent_id
        .clone()
        .ok_or_else(|| keystore_err("missing agent_id in keystore; complete signup first"))?;
    let roles = fetch_group_roles(&client, &mut ks, &opts.keystore_path, pass, &group_id).await?;
    if !roles.may_rename(&self_agent_id) {
        let mut err = CliError::local(
            ErrorCode::Forbidden,
            "only the group owner or an admin with the manage spaces right can rename a group",
        );
        err.body = err.body.with_hint("right_required");
        return Err(err);
    }
    let written =
        write_group_name(opts, &client, &mut ks, pass, &group_id, new_name.as_deref()).await?;
    let status = match new_name {
        Some(n) => GroupNameStatus::Set(n),
        None => GroupNameStatus::None,
    };
    print_name_result(
        opts,
        "Renamed group ",
        "Removed the name of group ",
        &group_id,
        &status,
        written.version,
    )?;
    rewrap_after_write(opts, &client, &mut ks, pass, &group_id).await;
    Ok(())
}

fn print_name_result(
    opts: &GlobalOpts,
    set_lead: &'static str,
    clear_lead: &'static str,
    group_id: &str,
    status: &GroupNameStatus,
    version: u64,
) -> Result<(), CliError> {
    if opts.json_output {
        let mut out = json!({ "group_id": group_id, "version": version });
        status.insert_json(&mut out, group_id, opts.unsafe_raw)?;
        println!("{}", serde_json::to_string_pretty(&out).unwrap_or_default());
        return Ok(());
    }
    let mut out = TextOutputBuilder::new(opts.unsafe_raw);
    let lead = if status.name().is_some() {
        set_lead
    } else {
        clear_lead
    };
    out.header()
        .lit(lead)
        .id(IdKind::Channel, PeerFieldLabel::GroupId, group_id)
        .finish();
    status.push_text(&mut out);
    out.print_always_wrapped("group:rename")
}
