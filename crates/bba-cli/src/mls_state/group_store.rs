//! Encrypted per-group local MLS store under `<mls-state-filename>.groups/<canonical_device_id>/`:
//! - `index.enc` (`BBAGIX01`, `<= 16 MiB`): device group index with monotonic `group_index_generation`
//! - `<grp_id>.enc` (`BBAGRP01`, `<= 48 MiB`): epoch-static compact Postcard group state
//! - `<grp_id>.secrets.enc` (`BBAMSC01`, `<= 4 MiB`): per-message `MessageSecrets` overlay
//! - `<grp_id>.pending.enc` (`BBAPCM01`, `<= 48 MiB`): in-flight staged commit replay payload
//! - `<grp_id>.reset.enc` (`BBARST01`, `<= 48 MiB`): reserved External Commit reset staging container
//!
//! All files use HKDF-SHA-384 subkeys derived from `LocalMlsStateV2::external_store_key` with
//! AES-256-GCM, constant-time 16-byte header `key_fp` verification prior to decryption, `0o700`
//! non-symlink directories, `0o600` `O_NOFOLLOW | O_NONBLOCK` regular files, atomic sibling temp
//! renames + dir `fsync`, and strict cross-file write ordering under `.bba-mls-state.lock`.

use super::io::{
    MlsStateLock, apply_safe_secret_open_flags, save_mls_state_locked, sync_parent_dir,
};
use super::types::{
    ChannelGroupIndexEntry, ChannelGroupIndexFileV1, ChannelGroupStateFileV1,
    ChannelMessageSecretsFileV1, ChannelPendingCommitFileV1, EXTERNAL_GROUP_STORE_SCHEMA_VERSION,
    HKDF_SALT_GROUP_INDEX_V1, HKDF_SALT_GROUP_PENDING_COMMIT_V1, HKDF_SALT_GROUP_RESET_V1,
    HKDF_SALT_GROUP_SECRETS_V1, HKDF_SALT_GROUP_STATE_V1, LocalMlsStateV2,
    MAGIC_GROUP_INDEX_V1, MAGIC_GROUP_PENDING_COMMIT_V1, MAGIC_GROUP_RESET_V1,
    MAGIC_GROUP_SECRETS_V1, MAGIC_GROUP_STATE_V1, MAX_GROUP_INDEX_FILE_BYTES,
    MAX_GROUP_PENDING_COMMIT_FILE_BYTES, MAX_GROUP_SECRETS_FILE_BYTES, MAX_GROUP_STATE_FILE_BYTES,
    MlsStateError, PendingCommitReplayPayload, PendingLocalMlsCommit, PersistedMlsGroupState,
};
use bba_crypto::{
    EXTERNAL_STORE_KEY_FP_LEN, EXTERNAL_STORE_KEY_LEN, MlsAgentClient, MlsGroup,
    MlsStorageDirtyState, PersistedMlsGroupSnapshot, aes256_gcm_open, aes256_gcm_seal,
    constant_time_eq_bytes, derive_external_store_key_fingerprint, derive_external_store_subkey,
    random_bytes,
};
use bba_proto::{ErrorCode, IdKind, format_typed_id, parse_typed_id};
use serde::Serialize;
use serde::de::DeserializeOwned;
use std::collections::BTreeMap;
use std::ffi::OsString;
use std::fs::OpenOptions;
use std::io::{Read as _, Write as _};
use std::path::{Path, PathBuf};
use zeroize::Zeroizing;

/// Container binary header length: `8 B magic || 16 B key_fp || 12 B nonce`.
const CONTAINER_HEADER_BYTES: usize = 8 + EXTERNAL_STORE_KEY_FP_LEN + 12;
/// Minimum valid binary container size: header + 16-byte AES-256-GCM authentication tag.
const MIN_CONTAINER_BYTES: usize = CONTAINER_HEADER_BYTES + 16;

type ResolvedSecretsOverlay = (u64, Option<(Vec<u8>, Vec<u8>)>, u64);

const AAD_PREFIX_GROUP_INDEX: &[u8] = b"bba-mls-group-index-v1:";
const AAD_PREFIX_GROUP_STATE: &[u8] = b"bba-mls-group-v1:";
const AAD_PREFIX_GROUP_SECRETS: &[u8] = b"bba-mls-secrets-v1:";
const AAD_PREFIX_GROUP_PENDING_COMMIT: &[u8] = b"bba-mls-pending-commit-v1:";
#[allow(
    dead_code,
    reason = "reserved for the upcoming --reset-local-state staging slice"
)]
const AAD_PREFIX_GROUP_RESET: &[u8] = b"bba-mls-reset-v1:";

/// Injective sibling root directory `<mls-state-filename>.groups/` for per-group MLS state files.
///
/// Examples:
/// - `~/.hgy/mls-state.enc` -> `~/.hgy/mls-state.enc.groups`
/// - `<dir>/alice.enc` -> `<dir>/alice.enc.groups`
/// - `<dir>/alice` -> `<dir>/alice.groups`
#[must_use]
pub fn groups_root_dir(mls_state_path: &Path) -> PathBuf {
    let mut os: OsString = mls_state_path.as_os_str().to_os_string();
    os.push(".groups");
    PathBuf::from(os)
}

/// Validate and canonicalize a `dev_...` device ID (`^dev_[0-9a-z]+$`).
pub fn canonical_device_id(device_id: &str) -> Result<String, MlsStateError> {
    let raw = parse_typed_id(IdKind::Device, device_id)
        .map_err(|e| MlsStateError::new(ErrorCode::InvalidIdPrefix, e.to_string()))?;
    Ok(format_typed_id(IdKind::Device, raw))
}

/// Validate and canonicalize a `grp_...` group ID (`^grp_[0-9a-z]+$`).
pub fn canonical_group_id(group_id: &str) -> Result<String, MlsStateError> {
    let raw = parse_typed_id(IdKind::Channel, group_id)
        .map_err(|e| MlsStateError::new(ErrorCode::InvalidIdPrefix, e.to_string()))?;
    Ok(format_typed_id(IdKind::Channel, raw))
}

/// Per-device directory `<mls-state-filename>.groups/<canonical_device_id>/`.
pub fn device_groups_dir(mls_state_path: &Path, device_id: &str) -> Result<PathBuf, MlsStateError> {
    let canon_dev = canonical_device_id(device_id)?;
    Ok(groups_root_dir(mls_state_path).join(canon_dev))
}

enum ContainerOpenOutcome<T> {
    Ok(T),
    WrongKeyFingerprint,
}

fn is_known_group_store_magic(prefix: &[u8]) -> bool {
    prefix.len() >= 8
        && matches!(
            &prefix[..8],
            b"BBAGIX01" | b"BBAGRP01" | b"BBAMSC01" | b"BBAPCM01" | b"BBARST01"
        )
}

fn is_group_store_orphan_tmp_name(name: &str) -> bool {
    name.ends_with(".tmp")
        && (name.starts_with(".bba-gix-")
            || name.starts_with(".bba-grp-")
            || name.starts_with(".bba-msc-")
            || name.starts_with(".bba-pcm-")
            || name.starts_with(".bba-rst-"))
}

/// Parse a bare `<canonical_group_id>.enc` filename (excluding `.secrets.enc`, `.pending.enc`,
/// `.reset.enc`, `.foreign-*`, and temp files) returning its canonical `grp_...` string.
fn parse_group_state_filename(file_name: &str) -> Option<String> {
    let stem = file_name.strip_suffix(".enc")?;
    if stem.contains('.') {
        return None;
    }
    let canon = canonical_group_id(stem).ok()?;
    (canon == stem).then_some(canon)
}

fn ensure_private_dir_no_symlink(dir: &Path, label: &str) -> Result<(), MlsStateError> {
    match std::fs::symlink_metadata(dir) {
        Ok(meta) => {
            if meta.file_type().is_symlink() {
                return Err(MlsStateError::new(
                    ErrorCode::InvalidInput,
                    format!("refusing symlink {label} directory {}", dir.display()),
                ));
            }
            if !meta.file_type().is_dir() {
                return Err(MlsStateError::new(
                    ErrorCode::InvalidInput,
                    format!("{label} path {} must be a directory", dir.display()),
                ));
            }
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt as _;
                let mode = meta.permissions().mode() & 0o777;
                if mode & 0o077 != 0 {
                    return Err(MlsStateError::new(
                        ErrorCode::InvalidInput,
                        format!(
                            "refusing insecure {label} directory {} (mode {:04o}; expected 0700)",
                            dir.display(),
                            mode
                        ),
                    ));
                }
            }
            Ok(())
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            #[cfg(unix)]
            {
                use std::os::unix::fs::DirBuilderExt as _;
                std::fs::DirBuilder::new()
                    .mode(0o700)
                    .create(dir)
                    .map_err(|err| {
                        MlsStateError::new(
                            ErrorCode::InternalError,
                            format!("create {label} directory {}: {err}", dir.display()),
                        )
                    })?;
            }
            #[cfg(not(unix))]
            std::fs::create_dir(dir).map_err(|err| {
                MlsStateError::new(
                    ErrorCode::InternalError,
                    format!("create {label} directory {}: {err}", dir.display()),
                )
            })?;
            if let Some(parent) = dir.parent().filter(|p| !p.as_os_str().is_empty()) {
                sync_parent_dir(parent);
            }
            Ok(())
        }
        Err(e) => Err(MlsStateError::new(
            ErrorCode::InternalError,
            format!("stat {label} directory {}: {e}", dir.display()),
        )),
    }
}

fn verify_existing_dir_no_symlink(dir: &Path, label: &str) -> Result<bool, MlsStateError> {
    match std::fs::symlink_metadata(dir) {
        Ok(meta) => {
            if meta.file_type().is_symlink() {
                return Err(MlsStateError::new(
                    ErrorCode::InvalidInput,
                    format!("refusing symlink {label} directory {}", dir.display()),
                ));
            }
            if !meta.file_type().is_dir() {
                return Err(MlsStateError::new(
                    ErrorCode::InvalidInput,
                    format!("{label} path {} must be a directory", dir.display()),
                ));
            }
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt as _;
                let mode = meta.permissions().mode() & 0o777;
                if mode & 0o077 != 0 {
                    return Err(MlsStateError::new(
                        ErrorCode::InvalidInput,
                        format!(
                            "refusing insecure {label} directory {} (mode {:04o}; expected 0700)",
                            dir.display(),
                            mode
                        ),
                    ));
                }
            }
            Ok(true)
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(false),
        Err(e) => Err(MlsStateError::new(
            ErrorCode::InternalError,
            format!("stat {label} directory {}: {e}", dir.display()),
        )),
    }
}

pub(crate) fn read_bounded_secret_file(
    path: &Path,
    max_bytes: u64,
    label: &str,
) -> Result<Option<Zeroizing<Vec<u8>>>, MlsStateError> {
    let link_meta = match std::fs::symlink_metadata(path) {
        Ok(m) => m,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => {
            return Err(MlsStateError::new(
                ErrorCode::InternalError,
                format!("stat {label} {}: {e}", path.display()),
            ));
        }
    };
    if link_meta.file_type().is_symlink() {
        return Err(MlsStateError::new(
            ErrorCode::InvalidInput,
            format!("refusing symlink {label} {}", path.display()),
        ));
    }
    if !link_meta.file_type().is_file() {
        return Err(MlsStateError::new(
            ErrorCode::InvalidInput,
            format!("{label} {} must be a regular file", path.display()),
        ));
    }
    let mut open_opts = OpenOptions::new();
    open_opts.read(true);
    #[cfg(unix)]
    apply_safe_secret_open_flags(&mut open_opts);
    let file = open_opts.open(path).map_err(|e| {
        MlsStateError::new(
            ErrorCode::InternalError,
            format!("open {label} {}: {e}", path.display()),
        )
    })?;
    let meta = file.metadata().map_err(|e| {
        MlsStateError::new(
            ErrorCode::InternalError,
            format!("fstat {label} {}: {e}", path.display()),
        )
    })?;
    if !meta.file_type().is_file() {
        return Err(MlsStateError::new(
            ErrorCode::InvalidInput,
            format!("{label} {} must be a regular file", path.display()),
        ));
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::{MetadataExt as _, PermissionsExt as _};
        if meta.dev() != link_meta.dev() || meta.ino() != link_meta.ino() {
            return Err(MlsStateError::new(
                ErrorCode::InvalidInput,
                format!("{label} {} changed during open", path.display()),
            ));
        }
        let mode = meta.permissions().mode() & 0o777;
        if mode & 0o177 != 0 {
            return Err(MlsStateError::new(
                ErrorCode::InvalidInput,
                format!(
                    "refusing insecure {label} {} (mode {:04o}; expected 0600)",
                    path.display(),
                    mode
                ),
            ));
        }
    }
    if meta.len() > max_bytes {
        return Err(MlsStateError::new(
            ErrorCode::PayloadTooLarge,
            format!(
                "{label} {} exceeds maximum size ({max_bytes} bytes)",
                path.display()
            ),
        ));
    }
    let mut buf = Zeroizing::new(Vec::with_capacity(meta.len() as usize));
    file.take(max_bytes + 1)
        .read_to_end(&mut buf)
        .map_err(|e| {
            MlsStateError::new(
                ErrorCode::InternalError,
                format!("read {label} {}: {e}", path.display()),
            )
        })?;
    if buf.len() as u64 > max_bytes {
        return Err(MlsStateError::new(
            ErrorCode::PayloadTooLarge,
            format!(
                "{label} {} exceeds maximum size ({max_bytes} bytes)",
                path.display()
            ),
        ));
    }
    Ok(Some(buf))
}

fn random_hex_16() -> Result<String, MlsStateError> {
    let rand_suffix = random_bytes::<8>()
        .map_err(|e| MlsStateError::new(ErrorCode::InternalError, e.to_string()))?;
    let mut hex = String::with_capacity(16);
    for b in rand_suffix {
        use std::fmt::Write as _;
        let _ = write!(&mut hex, "{b:02x}");
    }
    Ok(hex)
}

fn atomic_write_secret_file(
    dir: &Path,
    target: &Path,
    tmp_prefix: &str,
    bytes: &[u8],
    label: &str,
) -> Result<(), MlsStateError> {
    if let Ok(meta) = std::fs::symlink_metadata(target) {
        if meta.file_type().is_symlink() {
            return Err(MlsStateError::new(
                ErrorCode::InvalidInput,
                format!("refusing symlink target {label} {}", target.display()),
            ));
        }
        if !meta.file_type().is_file() {
            return Err(MlsStateError::new(
                ErrorCode::InvalidInput,
                format!("target {label} {} must be a regular file", target.display()),
            ));
        }
    }
    let hex = random_hex_16()?;
    let tmp_path = dir.join(format!(".bba-{tmp_prefix}-{hex}.tmp"));
    let mut open_opts = OpenOptions::new();
    open_opts.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt as _;
        open_opts.mode(0o600);
        apply_safe_secret_open_flags(&mut open_opts);
    }
    let mut file = open_opts.open(&tmp_path).map_err(|e| {
        MlsStateError::new(
            ErrorCode::InternalError,
            format!("create temp {label} {}: {e}", tmp_path.display()),
        )
    })?;
    if let Err(e) = file.write_all(bytes).and_then(|()| file.sync_all()) {
        let _ = std::fs::remove_file(&tmp_path);
        return Err(MlsStateError::new(
            ErrorCode::InternalError,
            format!("write temp {label} {}: {e}", tmp_path.display()),
        ));
    }
    drop(file);
    if let Ok(meta) = std::fs::symlink_metadata(target)
        && meta.file_type().is_symlink()
    {
        let _ = std::fs::remove_file(&tmp_path);
        return Err(MlsStateError::new(
            ErrorCode::InvalidInput,
            format!("refusing symlink target {label} {}", target.display()),
        ));
    }
    if let Err(e) = std::fs::rename(&tmp_path, target) {
        let _ = std::fs::remove_file(&tmp_path);
        return Err(MlsStateError::new(
            ErrorCode::InternalError,
            format!("rename temp {label} -> {}: {e}", target.display()),
        ));
    }
    sync_parent_dir(dir);
    Ok(())
}

fn unlink_regular_file_if_exists(
    dir: &Path,
    target: &Path,
    label: &str,
) -> Result<bool, MlsStateError> {
    match std::fs::symlink_metadata(target) {
        Ok(meta) => {
            if meta.file_type().is_symlink() {
                return Err(MlsStateError::new(
                    ErrorCode::InvalidInput,
                    format!("refusing to unlink symlink {label} {}", target.display()),
                ));
            }
            if !meta.file_type().is_file() {
                return Err(MlsStateError::new(
                    ErrorCode::InvalidInput,
                    format!("{label} {} must be a regular file", target.display()),
                ));
            }
            std::fs::remove_file(target).map_err(|e| {
                MlsStateError::new(
                    ErrorCode::InternalError,
                    format!("unlink {label} {}: {e}", target.display()),
                )
            })?;
            sync_parent_dir(dir);
            Ok(true)
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(false),
        Err(e) => Err(MlsStateError::new(
            ErrorCode::InternalError,
            format!("stat {label} {}: {e}", target.display()),
        )),
    }
}

#[allow(
    clippy::too_many_arguments,
    reason = "private binary-container seal helper binds magic, key_fp, subkey, AAD, ceiling, value, label, and overflow hint"
)]
fn seal_binary_container<T: Serialize>(
    magic: &[u8; 8],
    key_fp: &[u8; EXTERNAL_STORE_KEY_FP_LEN],
    subkey: &[u8; EXTERNAL_STORE_KEY_LEN],
    aad: &[u8],
    max_bytes: u64,
    value: &T,
    label: &str,
    overflow_hint: &str,
) -> Result<Vec<u8>, MlsStateError> {
    let plain = Zeroizing::new(postcard::to_allocvec(value).map_err(|e| {
        MlsStateError::new(
            ErrorCode::InternalError,
            format!("serialize {label}: {e}"),
        )
    })?);
    let (nonce, ct) = aes256_gcm_seal(subkey, aad, &plain)
        .map_err(|e| MlsStateError::new(ErrorCode::InternalError, format!("seal {label}: {e}")))?;
    let total_len = CONTAINER_HEADER_BYTES.saturating_add(ct.len());
    if total_len as u64 > max_bytes {
        return Err(MlsStateError::new(
            ErrorCode::PayloadTooLarge,
            format!(
                "refusing to write {label} exceeding maximum size ({total_len} > {max_bytes} bytes){overflow_hint}"
            ),
        ));
    }
    let mut out = Vec::with_capacity(total_len);
    out.extend_from_slice(magic);
    out.extend_from_slice(key_fp);
    out.extend_from_slice(&nonce);
    out.extend_from_slice(&ct);
    Ok(out)
}

fn open_binary_container<T: DeserializeOwned>(
    raw: &[u8],
    expected_magic: &[u8; 8],
    expected_key_fp: &[u8; EXTERNAL_STORE_KEY_FP_LEN],
    subkey: &[u8; EXTERNAL_STORE_KEY_LEN],
    aad: &[u8],
    path: &Path,
    label: &str,
) -> Result<ContainerOpenOutcome<T>, MlsStateError> {
    if raw.len() < MIN_CONTAINER_BYTES {
        return Err(MlsStateError::new(
            ErrorCode::InvalidInput,
            format!(
                "truncated {label} {} ({} bytes; minimum {MIN_CONTAINER_BYTES})",
                path.display(),
                raw.len()
            ),
        ));
    }
    if &raw[..8] != expected_magic {
        return Err(MlsStateError::new(
            ErrorCode::InvalidInput,
            format!("invalid magic header in {label} {}", path.display()),
        ));
    }
    // Constant-time key fingerprint verification BEFORE AEAD decryption distinguishes wrong-key
    // files (such as recreated mls-state.enc or copied device files) from AEAD tampering.
    if !constant_time_eq_bytes(&raw[8..24], expected_key_fp) {
        return Ok(ContainerOpenOutcome::WrongKeyFingerprint);
    }
    let mut nonce = [0u8; 12];
    nonce.copy_from_slice(&raw[24..36]);
    let plain = Zeroizing::new(aes256_gcm_open(subkey, &nonce, aad, &raw[36..]).map_err(|e| {
        MlsStateError::new(
            ErrorCode::Unauthorized,
            format!(
                "AEAD authentication failed opening {label} {} (corrupted or tampered file): {e}",
                path.display()
            ),
        )
    })?);
    let (decoded, trailing) = postcard::take_from_bytes::<T>(&plain).map_err(|e| {
        MlsStateError::new(
            ErrorCode::InvalidInput,
            format!("decode {label} {}: {e}", path.display()),
        )
    })?;
    if !trailing.is_empty() {
        return Err(MlsStateError::new(
            ErrorCode::InvalidInput,
            format!(
                "unexpected {} trailing byte(s) in {label} {}",
                trailing.len(),
                path.display()
            ),
        ));
    }
    Ok(ContainerOpenOutcome::Ok(decoded))
}

fn build_scoped_aad(
    prefix: &[u8],
    scope_id: &str,
    key_fp: &[u8; EXTERNAL_STORE_KEY_FP_LEN],
) -> Vec<u8> {
    let mut aad = Vec::with_capacity(prefix.len() + scope_id.len() + 1 + key_fp.len());
    aad.extend_from_slice(prefix);
    aad.extend_from_slice(scope_id.as_bytes());
    aad.push(0x00);
    aad.extend_from_slice(key_fp);
    aad
}

/// Encrypted per-group MLS store manager bound to one `(mls_state_path, agent_id, device_id,
/// trusted_origin, external_store_key)` tuple.
pub struct MlsGroupStore {
    mls_state_path: PathBuf,
    groups_root: PathBuf,
    device_dir: PathBuf,
    agent_id: String,
    device_id: String,
    trusted_origin: String,
    external_store_key: Zeroizing<[u8; EXTERNAL_STORE_KEY_LEN]>,
    key_fp: [u8; EXTERNAL_STORE_KEY_FP_LEN],
}

impl MlsGroupStore {
    /// Construct a device-scoped per-group store bound to `state`'s `external_store_key`.
    pub fn from_state(mls_state_path: &Path, state: &LocalMlsStateV2) -> Result<Self, MlsStateError> {
        Self::new(
            mls_state_path,
            &state.agent_id,
            &state.device_id,
            &state.trusted_origin,
            state.external_store_key,
        )
    }

    /// Construct a device-scoped per-group store from explicit identity and root key material.
    pub fn new(
        mls_state_path: &Path,
        agent_id: &str,
        device_id: &str,
        trusted_origin: &str,
        external_store_key: [u8; EXTERNAL_STORE_KEY_LEN],
    ) -> Result<Self, MlsStateError> {
        let canon_dev = canonical_device_id(device_id)?;
        let key_fp = derive_external_store_key_fingerprint(
            &external_store_key,
            agent_id,
            &canon_dev,
            trusted_origin,
        )
        .map_err(|e| MlsStateError::new(ErrorCode::InternalError, e.to_string()))?;
        let groups_root = groups_root_dir(mls_state_path);
        let device_dir = groups_root.join(&canon_dev);
        Ok(Self {
            mls_state_path: mls_state_path.to_path_buf(),
            groups_root,
            device_dir,
            agent_id: agent_id.to_string(),
            device_id: canon_dev,
            trusted_origin: trusted_origin.to_string(),
            external_store_key: Zeroizing::new(external_store_key),
            key_fp,
        })
    }

    /// Return the 16-byte header key fingerprint bound to this store.
    #[must_use]
    pub fn key_fingerprint(&self) -> [u8; EXTERNAL_STORE_KEY_FP_LEN] {
        self.key_fp
    }

    /// Return `<mls-state-filename>.groups/<canonical_device_id>/`.
    #[must_use]
    pub fn device_dir(&self) -> &Path {
        &self.device_dir
    }

    /// Return `<mls-state-filename>.groups/<canonical_device_id>/index.enc`.
    #[must_use]
    pub fn index_path(&self) -> PathBuf {
        self.device_dir.join("index.enc")
    }

    /// Return `<mls-state-filename>.groups/<canonical_device_id>/<canonical_group_id>.enc`.
    pub fn group_state_path(&self, group_id: &str) -> Result<PathBuf, MlsStateError> {
        let canon = canonical_group_id(group_id)?;
        Ok(self.device_dir.join(format!("{canon}.enc")))
    }

    /// Return `<mls-state-filename>.groups/<canonical_device_id>/<canonical_group_id>.secrets.enc`.
    pub fn group_secrets_path(&self, group_id: &str) -> Result<PathBuf, MlsStateError> {
        let canon = canonical_group_id(group_id)?;
        Ok(self.device_dir.join(format!("{canon}.secrets.enc")))
    }

    /// Return `<mls-state-filename>.groups/<canonical_device_id>/<canonical_group_id>.pending.enc`.
    pub fn group_pending_commit_path(&self, group_id: &str) -> Result<PathBuf, MlsStateError> {
        let canon = canonical_group_id(group_id)?;
        Ok(self.device_dir.join(format!("{canon}.pending.enc")))
    }

    /// Return `<mls-state-filename>.groups/<canonical_device_id>/<canonical_group_id>.reset.enc`.
    pub fn group_reset_path(&self, group_id: &str) -> Result<PathBuf, MlsStateError> {
        let canon = canonical_group_id(group_id)?;
        Ok(self.device_dir.join(format!("{canon}.reset.enc")))
    }

    fn ensure_device_dirs(&self) -> Result<(), MlsStateError> {
        if let Some(parent) = self
            .mls_state_path
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
        {
            super::io::ensure_private_parent_dir(parent)?;
        }
        ensure_private_dir_no_symlink(&self.groups_root, "mls-groups root")?;
        ensure_private_dir_no_symlink(&self.device_dir, "mls-groups device")?;
        Ok(())
    }

    fn verify_existing_device_dir(&self) -> Result<bool, MlsStateError> {
        if !verify_existing_dir_no_symlink(&self.groups_root, "mls-groups root")? {
            return Ok(false);
        }
        verify_existing_dir_no_symlink(&self.device_dir, "mls-groups device")
    }

    fn index_hkdf_info(&self) -> Vec<u8> {
        format!(
            "{}\0{}\0{}",
            self.agent_id, self.device_id, self.trusted_origin
        )
        .into_bytes()
    }

    fn group_hkdf_info(&self, canon_grp: &str) -> Vec<u8> {
        format!(
            "{}\0{}\0{}\0{canon_grp}",
            self.agent_id, self.device_id, self.trusted_origin
        )
        .into_bytes()
    }

    fn derive_subkey(&self, salt: &[u8], info: &[u8]) -> Result<Zeroizing<[u8; 32]>, MlsStateError> {
        derive_external_store_subkey(&self.external_store_key, salt, info)
            .map_err(|e| MlsStateError::new(ErrorCode::InternalError, e.to_string()))
    }

    /// Reclaim orphaned `.bba-{gix,grp,msc,pcm,rst}-*.tmp` files (refusing symlinks) and report
    /// any existing `.foreign-*` files on stderr without ever deleting `.foreign-*` files.
    pub fn sweep_orphans_and_report_foreign(&self) -> Result<(), MlsStateError> {
        if !self.verify_existing_device_dir()? {
            return Ok(());
        }
        let entries = std::fs::read_dir(&self.device_dir).map_err(|e| {
            MlsStateError::new(
                ErrorCode::InternalError,
                format!("read_dir {}: {e}", self.device_dir.display()),
            )
        })?;
        let mut swept_any = false;
        let mut foreign_count = 0usize;
        let mut foreign_bytes = 0u64;
        for entry in entries {
            let entry = match entry {
                Ok(e) => e,
                Err(_) => continue,
            };
            let path = entry.path();
            let Some(name) = entry.file_name().to_str().map(str::to_string) else {
                continue;
            };
            let Ok(meta) = std::fs::symlink_metadata(&path) else {
                continue;
            };
            if is_group_store_orphan_tmp_name(&name) {
                if meta.file_type().is_symlink() {
                    return Err(MlsStateError::new(
                        ErrorCode::InvalidInput,
                        format!("refusing symlink orphan temp file {}", path.display()),
                    ));
                }
                if meta.file_type().is_file() && std::fs::remove_file(&path).is_ok() {
                    swept_any = true;
                }
            } else if name.contains(".foreign-") && meta.file_type().is_file() {
                foreign_count += 1;
                foreign_bytes = foreign_bytes.saturating_add(meta.len());
            }
        }
        if swept_any {
            sync_parent_dir(&self.device_dir);
        }
        if foreign_count > 0 {
            eprintln!(
                "hgy mls: warning: {foreign_count} quarantined foreign MLS state file(s) ({foreign_bytes} bytes) remain under {}; inspect or remove them once backups are no longer needed",
                self.device_dir.display()
            );
        }
        Ok(())
    }

    /// Quarantine every regular non-symlink `.enc` file under `<dev_id>/` whose 24-byte binary
    /// header matches one of the external group store magics and carries a different `key_fp`.
    fn quarantine_wrong_key_files(&self, now_ms: u64) -> Result<(usize, u64), MlsStateError> {
        if !self.verify_existing_device_dir()? {
            return Ok((0, 0));
        }
        let entries = std::fs::read_dir(&self.device_dir).map_err(|e| {
            MlsStateError::new(
                ErrorCode::InternalError,
                format!("read_dir {}: {e}", self.device_dir.display()),
            )
        })?;
        let mut quarantined_count = 0usize;
        let mut quarantined_bytes = 0u64;
        for entry in entries {
            let Ok(entry) = entry else {
                continue;
            };
            let path = entry.path();
            let Some(name) = entry.file_name().to_str().map(str::to_string) else {
                continue;
            };
            if !name.ends_with(".enc") {
                continue;
            }
            let Ok(meta) = std::fs::symlink_metadata(&path) else {
                continue;
            };
            if meta.file_type().is_symlink() || !meta.file_type().is_file() {
                continue;
            }
            let mut open_opts = OpenOptions::new();
            open_opts.read(true);
            #[cfg(unix)]
            apply_safe_secret_open_flags(&mut open_opts);
            let Ok(mut f) = open_opts.open(&path) else {
                continue;
            };
            let mut hdr = [0u8; 24];
            if f.read_exact(&mut hdr).is_err() {
                continue;
            }
            if !is_known_group_store_magic(&hdr)
                || constant_time_eq_bytes(&hdr[8..24], &self.key_fp)
            {
                continue;
            }
            let mut target_name = format!("{name}.foreign-{now_ms}");
            let mut target_path = self.device_dir.join(&target_name);
            if target_path.exists() {
                let tag = random_hex_16()?;
                target_name = format!("{name}.foreign-{now_ms}-{tag}");
                target_path = self.device_dir.join(&target_name);
            }
            std::fs::rename(&path, &target_path).map_err(|e| {
                MlsStateError::new(
                    ErrorCode::InternalError,
                    format!(
                        "quarantine wrong-key file {} -> {}: {e}",
                        path.display(),
                        target_path.display()
                    ),
                )
            })?;
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt as _;
                let _ = std::fs::set_permissions(
                    &target_path,
                    std::fs::Permissions::from_mode(0o600),
                );
            }
            quarantined_count += 1;
            quarantined_bytes = quarantined_bytes.saturating_add(meta.len());
        }
        if quarantined_count > 0 {
            sync_parent_dir(&self.device_dir);
        }
        Ok((quarantined_count, quarantined_bytes))
    }

    fn read_index_file_raw(&self) -> Result<Option<ContainerOpenOutcome<ChannelGroupIndexFileV1>>, MlsStateError> {
        let path = self.index_path();
        let Some(raw) = read_bounded_secret_file(&path, MAX_GROUP_INDEX_FILE_BYTES, "mls group index")?
        else {
            return Ok(None);
        };
        let info = self.index_hkdf_info();
        let subkey = self.derive_subkey(HKDF_SALT_GROUP_INDEX_V1, &info)?;
        let aad = build_scoped_aad(AAD_PREFIX_GROUP_INDEX, &self.device_id, &self.key_fp);
        let outcome = open_binary_container::<ChannelGroupIndexFileV1>(
            &raw,
            MAGIC_GROUP_INDEX_V1,
            &self.key_fp,
            &subkey,
            &aad,
            &path,
            "mls group index",
        )?;
        if let ContainerOpenOutcome::Ok(ref idx) = outcome {
            if idx.schema_version != EXTERNAL_GROUP_STORE_SCHEMA_VERSION {
                return Err(MlsStateError::new(
                    ErrorCode::InvalidInput,
                    format!(
                        "unsupported mls group index schema_version {} at {} (expected {EXTERNAL_GROUP_STORE_SCHEMA_VERSION})",
                        idx.schema_version,
                        path.display()
                    ),
                ));
            }
            if idx.agent_id != self.agent_id
                || idx.device_id != self.device_id
                || idx.trusted_origin != self.trusted_origin
            {
                return Err(MlsStateError::new(
                    ErrorCode::InvalidInput,
                    format!(
                        "mls group index {} identity mismatch (expected agent {} device {} on {})",
                        path.display(),
                        self.agent_id,
                        self.device_id,
                        self.trusted_origin
                    ),
                ));
            }
        }
        Ok(Some(outcome))
    }

    /// Atomically write `index.enc` (`BBAGIX01`, `<= 16 MiB`).
    pub fn write_index_file(&self, index: &ChannelGroupIndexFileV1) -> Result<(), MlsStateError> {
        self.ensure_device_dirs()?;
        let info = self.index_hkdf_info();
        let subkey = self.derive_subkey(HKDF_SALT_GROUP_INDEX_V1, &info)?;
        let aad = build_scoped_aad(AAD_PREFIX_GROUP_INDEX, &self.device_id, &self.key_fp);
        let sealed = seal_binary_container(
            MAGIC_GROUP_INDEX_V1,
            &self.key_fp,
            &subkey,
            &aad,
            MAX_GROUP_INDEX_FILE_BYTES,
            index,
            "mls group index",
            "; remove unused local group state to free space",
        )?;
        let target = self.index_path();
        atomic_write_secret_file(&self.device_dir, &target, "gix", &sealed, "mls group index")
    }

    /// Read `index.enc` read-only for device-recovery rotation (returning `Ok(None)` if absent or
    /// mismatched key fingerprint).
    pub(crate) fn read_index_for_rotation(&self) -> Result<Option<ChannelGroupIndexFileV1>, MlsStateError> {
        if !self.verify_existing_device_dir()? {
            return Ok(None);
        }
        match self.read_index_file_raw()? {
            Some(ContainerOpenOutcome::Ok(idx)) => Ok(Some(idx)),
            Some(ContainerOpenOutcome::WrongKeyFingerprint) | None => Ok(None),
        }
    }

    fn read_group_state_file_raw(
        &self,
        canon_grp: &str,
    ) -> Result<Option<ContainerOpenOutcome<ChannelGroupStateFileV1>>, MlsStateError> {
        let path = self.device_dir.join(format!("{canon_grp}.enc"));
        let Some(raw) =
            read_bounded_secret_file(&path, MAX_GROUP_STATE_FILE_BYTES, "mls group state")?
        else {
            return Ok(None);
        };
        let info = self.group_hkdf_info(canon_grp);
        let subkey = self.derive_subkey(HKDF_SALT_GROUP_STATE_V1, &info)?;
        let aad = build_scoped_aad(AAD_PREFIX_GROUP_STATE, canon_grp, &self.key_fp);
        let outcome = open_binary_container::<ChannelGroupStateFileV1>(
            &raw,
            MAGIC_GROUP_STATE_V1,
            &self.key_fp,
            &subkey,
            &aad,
            &path,
            "mls group state",
        )?;
        if let ContainerOpenOutcome::Ok(ref g) = outcome {
            if g.schema_version != EXTERNAL_GROUP_STORE_SCHEMA_VERSION {
                return Err(MlsStateError::new(
                    ErrorCode::InvalidInput,
                    format!(
                        "unsupported mls group state schema_version {} at {} (expected {EXTERNAL_GROUP_STORE_SCHEMA_VERSION})",
                        g.schema_version,
                        path.display()
                    ),
                ));
            }
            if g.agent_id != self.agent_id
                || g.device_id != self.device_id
                || g.trusted_origin != self.trusted_origin
                || g.group_id_typed != canon_grp
            {
                return Err(MlsStateError::new(
                    ErrorCode::InvalidInput,
                    format!(
                        "mls group state {} identity or group_id mismatch",
                        path.display()
                    ),
                ));
            }
        }
        Ok(Some(outcome))
    }

    fn write_group_state_file(
        &self,
        canon_grp: &str,
        file: &ChannelGroupStateFileV1,
    ) -> Result<(), MlsStateError> {
        self.ensure_device_dirs()?;
        let info = self.group_hkdf_info(canon_grp);
        let subkey = self.derive_subkey(HKDF_SALT_GROUP_STATE_V1, &info)?;
        let aad = build_scoped_aad(AAD_PREFIX_GROUP_STATE, canon_grp, &self.key_fp);
        let sealed = seal_binary_container(
            MAGIC_GROUP_STATE_V1,
            &self.key_fp,
            &subkey,
            &aad,
            MAX_GROUP_STATE_FILE_BYTES,
            file,
            "mls group state",
            "",
        )?;
        let target = self.device_dir.join(format!("{canon_grp}.enc"));
        atomic_write_secret_file(
            &self.device_dir,
            &target,
            &format!("grp-{canon_grp}"),
            &sealed,
            "mls group state",
        )
    }

    fn read_group_secrets_file_raw(
        &self,
        canon_grp: &str,
    ) -> Result<Option<ContainerOpenOutcome<ChannelMessageSecretsFileV1>>, MlsStateError> {
        let path = self.device_dir.join(format!("{canon_grp}.secrets.enc"));
        let Some(raw) =
            read_bounded_secret_file(&path, MAX_GROUP_SECRETS_FILE_BYTES, "mls group secrets")?
        else {
            return Ok(None);
        };
        let info = self.group_hkdf_info(canon_grp);
        let subkey = self.derive_subkey(HKDF_SALT_GROUP_SECRETS_V1, &info)?;
        let aad = build_scoped_aad(AAD_PREFIX_GROUP_SECRETS, canon_grp, &self.key_fp);
        let outcome = open_binary_container::<ChannelMessageSecretsFileV1>(
            &raw,
            MAGIC_GROUP_SECRETS_V1,
            &self.key_fp,
            &subkey,
            &aad,
            &path,
            "mls group secrets",
        )?;
        if let ContainerOpenOutcome::Ok(ref s) = outcome {
            if s.schema_version != EXTERNAL_GROUP_STORE_SCHEMA_VERSION {
                return Err(MlsStateError::new(
                    ErrorCode::InvalidInput,
                    format!(
                        "unsupported mls group secrets schema_version {} at {} (expected {EXTERNAL_GROUP_STORE_SCHEMA_VERSION})",
                        s.schema_version,
                        path.display()
                    ),
                ));
            }
            if s.agent_id != self.agent_id
                || s.device_id != self.device_id
                || s.trusted_origin != self.trusted_origin
                || s.group_id_typed != canon_grp
            {
                return Err(MlsStateError::new(
                    ErrorCode::InvalidInput,
                    format!(
                        "mls group secrets {} identity or group_id mismatch",
                        path.display()
                    ),
                ));
            }
        }
        Ok(Some(outcome))
    }

    fn write_group_secrets_file(
        &self,
        canon_grp: &str,
        file: &ChannelMessageSecretsFileV1,
    ) -> Result<(), MlsStateError> {
        self.ensure_device_dirs()?;
        let info = self.group_hkdf_info(canon_grp);
        let subkey = self.derive_subkey(HKDF_SALT_GROUP_SECRETS_V1, &info)?;
        let aad = build_scoped_aad(AAD_PREFIX_GROUP_SECRETS, canon_grp, &self.key_fp);
        let sealed = seal_binary_container(
            MAGIC_GROUP_SECRETS_V1,
            &self.key_fp,
            &subkey,
            &aad,
            MAX_GROUP_SECRETS_FILE_BYTES,
            file,
            "mls group secrets",
            "",
        )?;
        let target = self.device_dir.join(format!("{canon_grp}.secrets.enc"));
        atomic_write_secret_file(
            &self.device_dir,
            &target,
            &format!("msc-{canon_grp}"),
            &sealed,
            "mls group secrets",
        )
    }

    /// Resolve `<canon_grp>.secrets.enc` against `<canon_grp>.enc`:
    /// - `(secrets.epoch, secrets.state_gen) < (group.epoch, group.state_gen)` -> discard & unlink stale overlay
    /// - `==` -> return overlay `(key, val)` and `ratchet_generation`
    /// - `>` -> fail closed (`InvalidInput`, rolled-back `<grp>.enc` relative to `.secrets.enc`)
    fn resolve_secrets_overlay(
        &self,
        canon_grp: &str,
        group_file: &ChannelGroupStateFileV1,
    ) -> Result<ResolvedSecretsOverlay, MlsStateError> {
        match self.read_group_secrets_file_raw(canon_grp)? {
            None => Ok((0, None, group_file.updated_at_ms)),
            Some(ContainerOpenOutcome::WrongKeyFingerprint) => Err(MlsStateError::new(
                ErrorCode::InvalidInput,
                format!(
                    "mls group secrets {} key fingerprint mismatch against mls-state.enc",
                    self.device_dir
                        .join(format!("{canon_grp}.secrets.enc"))
                        .display()
                ),
            )),
            Some(ContainerOpenOutcome::Ok(secrets)) => {
                if secrets.mls_group_id != group_file.group.group_id {
                    return Err(MlsStateError::new(
                        ErrorCode::InvalidInput,
                        format!(
                            "mls group secrets {} MLS group_id mismatch against {canon_grp}.enc",
                            self.device_dir
                                .join(format!("{canon_grp}.secrets.enc"))
                                .display()
                        ),
                    ));
                }
                let sec_ver = (secrets.mls_epoch, secrets.state_generation);
                let grp_ver = (group_file.mls_epoch, group_file.state_generation);
                if sec_ver < grp_ver {
                    let path = self.device_dir.join(format!("{canon_grp}.secrets.enc"));
                    let _ = unlink_regular_file_if_exists(&self.device_dir, &path, "stale mls group secrets")?;
                    Ok((0, None, group_file.updated_at_ms))
                } else if sec_ver == grp_ver {
                    let updated = group_file.updated_at_ms.max(secrets.updated_at_ms);
                    Ok((
                        secrets.ratchet_generation,
                        Some((
                            secrets.message_secrets_key.clone(),
                            secrets.message_secrets_value.clone(),
                        )),
                        updated,
                    ))
                } else {
                    Err(MlsStateError::new(
                        ErrorCode::InvalidInput,
                        format!(
                            "detected local MLS group rollback for {canon_grp}: {canon_grp}.enc (epoch {}, state_gen {}) is behind {canon_grp}.secrets.enc (epoch {}, state_gen {}); refusing to continue to prevent MLS ratchet nonce reuse",
                            group_file.mls_epoch,
                            group_file.state_generation,
                            secrets.mls_epoch,
                            secrets.state_generation,
                        ),
                    ))
                }
            }
        }
    }

    /// Scan `<dev_id>/` for valid matching-`key_fp` `<grp_id>.enc` files not already listed in
    /// `index.groups`, reconciling them upward into `index.groups`.
    fn reconcile_orphan_group_files(
        &self,
        index: &mut ChannelGroupIndexFileV1,
    ) -> Result<usize, MlsStateError> {
        if !self.verify_existing_device_dir()? {
            return Ok(0);
        }
        let entries = std::fs::read_dir(&self.device_dir).map_err(|e| {
            MlsStateError::new(
                ErrorCode::InternalError,
                format!("read_dir {}: {e}", self.device_dir.display()),
            )
        })?;
        let mut orphan_group_names: Vec<String> = Vec::new();
        for entry in entries {
            let Ok(entry) = entry else {
                continue;
            };
            let Some(name) = entry.file_name().to_str().map(str::to_string) else {
                continue;
            };
            if let Some(canon_grp) = parse_group_state_filename(&name)
                && !index.groups.contains_key(&canon_grp)
            {
                orphan_group_names.push(canon_grp);
            }
        }
        orphan_group_names.sort();
        let mut recovered = 0usize;
        for canon_grp in orphan_group_names {
            match self.read_group_state_file_raw(&canon_grp)? {
                Some(ContainerOpenOutcome::Ok(group_file)) => {
                    let (ratchet_generation, _overlay, updated_at_ms) =
                        self.resolve_secrets_overlay(&canon_grp, &group_file)?;
                    index.groups.insert(
                        canon_grp,
                        ChannelGroupIndexEntry {
                            group_id: group_file.group.group_id.clone(),
                            mls_epoch: group_file.mls_epoch,
                            state_generation: group_file.state_generation,
                            ratchet_generation,
                            is_active: group_file.is_active,
                            forgetting: false,
                            updated_at_ms,
                        },
                    );
                    recovered += 1;
                }
                Some(ContainerOpenOutcome::WrongKeyFingerprint) => {
                    eprintln!(
                        "hgy mls: warning: skipping unindexed {canon_grp}.enc with mismatched key fingerprint under {}",
                        self.device_dir.display()
                    );
                }
                None => {}
            }
        }
        Ok(recovered)
    }

    /// Finish Phase 2–3 cleanup for any `forgetting == true` entries left behind by a crash during
    /// group deletion. Unlinks in fixed order: `.reset.enc` -> `.pending.enc` -> `.secrets.enc` ->
    /// `<grp>.enc`, then removes from `index` and clears ephemeral caches in `state`.
    fn resume_forgetting_entries(
        &self,
        index: &mut ChannelGroupIndexFileV1,
        state: &mut LocalMlsStateV2,
    ) -> Result<usize, MlsStateError> {
        let forgetting_ids: Vec<String> = index
            .groups
            .iter()
            .filter(|(_, e)| e.forgetting)
            .map(|(k, _)| k.clone())
            .collect();
        if forgetting_ids.is_empty() {
            return Ok(0);
        }
        let dir_exists = self.verify_existing_device_dir()?;
        for grp in &forgetting_ids {
            if dir_exists {
                for (path, label) in [
                    (self.group_reset_path(grp)?, "mls group reset"),
                    (self.group_pending_commit_path(grp)?, "mls pending commit"),
                    (self.group_secrets_path(grp)?, "mls group secrets"),
                    (self.group_state_path(grp)?, "mls group state"),
                ] {
                    let _ = unlink_regular_file_if_exists(&self.device_dir, &path, label)?;
                }
            }
            let _ = index.groups.remove(grp);
            let _ = index.inactive_channel_since_ms.remove(grp);
            state.clear_ephemeral_group_caches(grp);
        }
        Ok(forgetting_ids.len())
    }

    /// Load, verify, and reconcile `index.enc` against `state.group_index_generation` under
    /// `.bba-mls-state.lock`. Never opens already-indexed `<grp_id>.enc` files (preserving O(1)
    /// lazy session startup).
    pub fn load_or_reconcile_index(
        &self,
        state: &mut LocalMlsStateV2,
        passphrase: &[u8],
        now_ms: u64,
        state_existed: bool,
        lock: &MlsStateLock,
    ) -> Result<ChannelGroupIndexFileV1, MlsStateError> {
        self.sweep_orphans_and_report_foreign()?;
        let dir_exists = self.verify_existing_device_dir()?;
        let index_outcome = if dir_exists {
            self.read_index_file_raw()?
        } else {
            None
        };
        match index_outcome {
            Some(ContainerOpenOutcome::WrongKeyFingerprint) => {
                if state.group_index_generation == 0 {
                    let (q_count, q_bytes) = self.quarantine_wrong_key_files(now_ms)?;
                    if q_count > 0 {
                        eprintln!(
                            "hgy mls: warning: quarantined {q_count} stale foreign-key file(s) ({q_bytes} bytes) under {} to *.foreign-{now_ms} because mls-state.enc was freshly initialized with a new external_store_key",
                            self.device_dir.display()
                        );
                    }
                    Ok(ChannelGroupIndexFileV1::empty(
                        &self.agent_id,
                        &self.device_id,
                        &self.trusted_origin,
                    ))
                } else {
                    Err(MlsStateError::new(
                        ErrorCode::InvalidInput,
                        format!(
                            "mls group index {} key fingerprint mismatch against established mls-state.enc (group_index_generation={}); refusing to discard live MLS group keys",
                            self.index_path().display(),
                            state.group_index_generation
                        ),
                    ))
                }
            }
            Some(ContainerOpenOutcome::Ok(mut index)) => {
                if index.group_index_generation < state.group_index_generation {
                    return Err(MlsStateError::new(
                        ErrorCode::InvalidInput,
                        format!(
                            "detected local MLS state rollback: {} (group_index_generation={}) is behind {} (group_index_generation={}); refusing to continue to prevent MLS ratchet nonce reuse",
                            self.index_path().display(),
                            index.group_index_generation,
                            self.mls_state_path.display(),
                            state.group_index_generation
                        ),
                    ));
                }
                let mut need_persist_index = false;
                let mut need_persist_state = false;
                if index.group_index_generation > state.group_index_generation {
                    state.group_index_generation = index.group_index_generation;
                    need_persist_state = true;
                }
                if self.resume_forgetting_entries(&mut index, state)? > 0 {
                    need_persist_index = true;
                    need_persist_state = true;
                }
                if self.reconcile_orphan_group_files(&mut index)? > 0 {
                    need_persist_index = true;
                    need_persist_state = true;
                }
                if need_persist_index {
                    index.group_index_generation = index
                        .group_index_generation
                        .max(state.group_index_generation)
                        .saturating_add(1);
                    self.write_index_file(&index)?;
                    state.group_index_generation = index.group_index_generation;
                }
                if need_persist_state && state_existed {
                    save_mls_state_locked(&self.mls_state_path, passphrase, state, lock)?;
                }
                Ok(index)
            }
            None => {
                if state.group_index_generation == 0 {
                    if dir_exists {
                        let (q_count, q_bytes) = self.quarantine_wrong_key_files(now_ms)?;
                        if q_count > 0 {
                            eprintln!(
                                "hgy mls: warning: quarantined {q_count} stale foreign-key file(s) ({q_bytes} bytes) under {} to *.foreign-{now_ms}",
                                self.device_dir.display()
                            );
                        }
                    }
                    let mut index = ChannelGroupIndexFileV1::empty(
                        &self.agent_id,
                        &self.device_id,
                        &self.trusted_origin,
                    );
                    if dir_exists && self.reconcile_orphan_group_files(&mut index)? > 0 {
                        index.group_index_generation = 1;
                        self.write_index_file(&index)?;
                        state.group_index_generation = 1;
                        if state_existed {
                            save_mls_state_locked(&self.mls_state_path, passphrase, state, lock)?;
                        }
                    }
                    Ok(index)
                } else {
                    // Missing `index.enc` while `state.group_index_generation > 0`: rebuild by
                    // scanning `<dev_id>/` for all valid matching-`key_fp` `<grp_id>.enc` (and
                    // `.secrets.enc`) files, persist rebuilt `index.enc` FIRST and `mls-state.enc`
                    // SECOND, and warn loudly on stderr.
                    let mut rebuilt = ChannelGroupIndexFileV1::empty(
                        &self.agent_id,
                        &self.device_id,
                        &self.trusted_origin,
                    );
                    let recovered = self.reconcile_orphan_group_files(&mut rebuilt)?;
                    rebuilt.group_index_generation = state.group_index_generation.saturating_add(1);
                    self.write_index_file(&rebuilt)?;
                    state.group_index_generation = rebuilt.group_index_generation;
                    if state_existed {
                        save_mls_state_locked(&self.mls_state_path, passphrase, state, lock)?;
                    }
                    eprintln!(
                        "hgy mls: warning: {} was missing; rebuilt device group index from {} recovering {recovered} group(s) (any group whose <grp_id>.enc was also deleted must be rejoined with `hgy group join <grp_id>`)",
                        self.index_path().display(),
                        self.device_dir.display()
                    );
                    Ok(rebuilt)
                }
            }
        }
    }

    /// Lazily load one group (`<grp_id>.enc` + optional `<grp_id>.secrets.enc` overlay) into `mls`
    /// on demand, checking monotonic generations against `index.enc` (reconciling AHEAD files
    /// upward and failing closed on BEHIND or missing files).
    ///
    /// Returns `(group, index_was_reconciled_upward)`.
    pub fn load_group_lazy(
        &self,
        index: &mut ChannelGroupIndexFileV1,
        mls: &mut MlsAgentClient,
        channel_id: &str,
    ) -> Result<(Option<MlsGroup>, bool), MlsStateError> {
        let canon = canonical_group_id(channel_id)?;
        let Some(entry) = index.groups.get(&canon).cloned() else {
            return Ok((None, false));
        };
        if entry.forgetting {
            return Ok((None, false));
        }
        if mls.has_loaded_group(&entry.group_id) {
            let grp = mls
                .load_group(&entry.group_id)
                .map_err(|e| MlsStateError::new(ErrorCode::InternalError, e.to_string()))?;
            return Ok((grp, false));
        }
        let group_file = match self.read_group_state_file_raw(&canon)? {
            None => {
                return Err(MlsStateError::new(
                    ErrorCode::InvalidInput,
                    format!(
                        "missing local MLS group state file {} for indexed group {canon}; refusing to continue to prevent MLS state desync",
                        self.device_dir.join(format!("{canon}.enc")).display()
                    ),
                ));
            }
            Some(ContainerOpenOutcome::WrongKeyFingerprint) => {
                return Err(MlsStateError::new(
                    ErrorCode::InvalidInput,
                    format!(
                        "mls group state {} key fingerprint mismatch against mls-state.enc",
                        self.device_dir.join(format!("{canon}.enc")).display()
                    ),
                ));
            }
            Some(ContainerOpenOutcome::Ok(g)) => g,
        };
        if group_file.group.group_id != entry.group_id {
            return Err(MlsStateError::new(
                ErrorCode::InvalidInput,
                format!(
                    "mls group state {} MLS group_id does not match index.enc entry for {canon}",
                    self.device_dir.join(format!("{canon}.enc")).display()
                ),
            ));
        }
        let (effective_ratchet_gen, overlay, updated_at_ms) =
            self.resolve_secrets_overlay(&canon, &group_file)?;
        let disk_ver = (
            group_file.mls_epoch,
            group_file.state_generation,
            effective_ratchet_gen,
        );
        let idx_ver = (
            entry.mls_epoch,
            entry.state_generation,
            entry.ratchet_generation,
        );
        if disk_ver < idx_ver {
            return Err(MlsStateError::new(
                ErrorCode::InvalidInput,
                format!(
                    "detected local MLS group rollback for {canon}: on-disk state (epoch {}, state_gen {}, ratchet_gen {}) is behind index.enc (epoch {}, state_gen {}, ratchet_gen {}); refusing to continue to prevent MLS ratchet nonce reuse",
                    disk_ver.0, disk_ver.1, disk_ver.2, idx_ver.0, idx_ver.1, idx_ver.2
                ),
            ));
        }
        let mut reconciled = false;
        if disk_ver > idx_ver || group_file.is_active != entry.is_active {
            if let Some(slot) = index.groups.get_mut(&canon) {
                slot.mls_epoch = group_file.mls_epoch;
                slot.state_generation = group_file.state_generation;
                slot.ratchet_generation = effective_ratchet_gen;
                slot.is_active = group_file.is_active;
                slot.updated_at_ms = updated_at_ms;
            }
            reconciled = true;
        }
        let snap = PersistedMlsGroupSnapshot {
            group_id: group_file.group.group_id.clone(),
            entries: group_file.group.entries.clone(),
        };
        let overlay_ref = overlay
            .as_ref()
            .map(|(k, v)| (k.as_slice(), v.as_slice()));
        mls.insert_group_snapshot(&snap, overlay_ref)
            .map_err(|e| MlsStateError::new(ErrorCode::InvalidInput, e.to_string()))?;
        let grp = mls
            .load_group(&entry.group_id)
            .map_err(|e| MlsStateError::new(ErrorCode::InternalError, e.to_string()))?;
        Ok((grp, reconciled))
    }

    /// Persist dirty loaded groups (using the `<grp>.secrets.enc` fast path when strictly
    /// `MessageSecrets` mutated and full `<grp>.enc` + `.secrets.enc` unlink otherwise), unlink
    /// any completed `.pending.enc` files, write `index.enc` BEFORE `mls-state.enc`, and persist
    /// `mls-state.enc` LAST.
    #[allow(
        clippy::too_many_arguments,
        reason = "coordinates crash-safe cross-file write ordering across per-group files, index.enc, and mls-state.enc"
    )]
    pub fn persist_dirty_groups_and_state(
        &self,
        state: &mut LocalMlsStateV2,
        index: &mut ChannelGroupIndexFileV1,
        index_dirty: &mut bool,
        mls: &MlsAgentClient,
        channel_group_ids: &BTreeMap<String, Vec<u8>>,
        unlink_pending_for: &[String],
        passphrase: &[u8],
        now_ms: u64,
        lock: &MlsStateLock,
    ) -> Result<(), MlsStateError> {
        for (chn_id, gid) in channel_group_ids {
            if !mls.has_loaded_group(gid) {
                continue;
            }
            let canon = canonical_group_id(chn_id)?;
            let dirty = mls
                .group_dirty_state(gid)
                .map_err(|e| MlsStateError::new(ErrorCode::InternalError, e.to_string()))?;
            let Some(live_grp) = mls
                .load_group(gid)
                .map_err(|e| MlsStateError::new(ErrorCode::InternalError, e.to_string()))?
            else {
                continue;
            };
            let live_epoch = live_grp.epoch().as_u64();
            let live_active = live_grp.is_active();
            let prev = index.groups.get(&canon).cloned();

            if let Some(ref p) = prev
                && p.group_id == *gid
                && p.mls_epoch == live_epoch
                && p.is_active == live_active
                && dirty == Some(MlsStorageDirtyState::Clean)
            {
                continue;
            }

            if let Some(ref p) = prev
                && p.group_id == *gid
                && p.mls_epoch == live_epoch
                && p.is_active == live_active
                && dirty == Some(MlsStorageDirtyState::MessageSecretsOnly)
                && let Some((ms_key, ms_val)) = mls
                    .export_group_message_secrets_entry(gid)
                    .map_err(|e| MlsStateError::new(ErrorCode::InternalError, e.to_string()))?
            {
                let next_ratchet = p.ratchet_generation.saturating_add(1);
                let secrets_file = ChannelMessageSecretsFileV1 {
                    schema_version: EXTERNAL_GROUP_STORE_SCHEMA_VERSION,
                    agent_id: self.agent_id.clone(),
                    device_id: self.device_id.clone(),
                    trusted_origin: self.trusted_origin.clone(),
                    group_id_typed: canon.clone(),
                    mls_group_id: gid.clone(),
                    mls_epoch: live_epoch,
                    state_generation: p.state_generation,
                    ratchet_generation: next_ratchet,
                    updated_at_ms: now_ms,
                    message_secrets_key: ms_key,
                    message_secrets_value: ms_val,
                };
                self.write_group_secrets_file(&canon, &secrets_file)?;
                if let Some(slot) = index.groups.get_mut(&canon) {
                    slot.ratchet_generation = next_ratchet;
                    slot.updated_at_ms = now_ms;
                }
                *index_dirty = true;
                mls.clear_group_dirty_keys(gid)
                    .map_err(|e| MlsStateError::new(ErrorCode::InternalError, e.to_string()))?;
                continue;
            }

            // Full group state rewrite: epoch advance, commit stage/clear/merge, new group join,
            // activity change, or any non-`MessageSecrets` storage key mutation.
            let Some(snap) = mls
                .export_group_snapshot(gid)
                .map_err(|e| MlsStateError::new(ErrorCode::InternalError, e.to_string()))?
            else {
                continue;
            };
            let next_state_gen = prev
                .as_ref()
                .map_or(1, |p| p.state_generation.saturating_add(1));
            let group_file = ChannelGroupStateFileV1 {
                schema_version: EXTERNAL_GROUP_STORE_SCHEMA_VERSION,
                agent_id: self.agent_id.clone(),
                device_id: self.device_id.clone(),
                trusted_origin: self.trusted_origin.clone(),
                group_id_typed: canon.clone(),
                mls_epoch: live_epoch,
                state_generation: next_state_gen,
                is_active: live_active,
                updated_at_ms: now_ms,
                group: PersistedMlsGroupState {
                    group_id: snap.group_id.clone(),
                    entries: snap.entries.clone(),
                },
            };
            self.write_group_state_file(&canon, &group_file)?;
            // Unlink any stale `.secrets.enc` AFTER `<grp>.enc` atomically advances.
            let secrets_path = self.device_dir.join(format!("{canon}.secrets.enc"));
            let _ = unlink_regular_file_if_exists(
                &self.device_dir,
                &secrets_path,
                "stale mls group secrets",
            )?;
            index.groups.insert(
                canon,
                ChannelGroupIndexEntry {
                    group_id: gid.clone(),
                    mls_epoch: live_epoch,
                    state_generation: next_state_gen,
                    ratchet_generation: 0,
                    is_active: live_active,
                    forgetting: false,
                    updated_at_ms: now_ms,
                },
            );
            *index_dirty = true;
            mls.clear_group_dirty_keys(gid)
                .map_err(|e| MlsStateError::new(ErrorCode::InternalError, e.to_string()))?;
        }

        // Unlink completed `.pending.enc` files AFTER `<grp>.enc` advanced and BEFORE index/state.
        for chn_id in unlink_pending_for {
            self.unlink_pending_commit(chn_id)?;
        }

        state.sync_core_from_client(mls)?;
        if *index_dirty {
            index.group_index_generation = index
                .group_index_generation
                .max(state.group_index_generation)
                .saturating_add(1);
            self.write_index_file(index)?;
            state.group_index_generation = index.group_index_generation;
            *index_dirty = false;
        }
        save_mls_state_locked(&self.mls_state_path, passphrase, state, lock)?;
        Ok(())
    }

    /// Persist a staged commit replay payload into isolated
    /// `<mls-state>.groups/<dev_id>/<grp_id>.pending.enc` (`BBAPCM01`, `<= 48 MiB`).
    pub fn write_pending_commit(
        &self,
        channel_id: &str,
        pending: &PendingLocalMlsCommit,
        payload: &PendingCommitReplayPayload,
    ) -> Result<(), MlsStateError> {
        let canon = canonical_group_id(channel_id)?;
        self.ensure_device_dirs()?;
        let file = ChannelPendingCommitFileV1 {
            schema_version: EXTERNAL_GROUP_STORE_SCHEMA_VERSION,
            agent_id: self.agent_id.clone(),
            device_id: self.device_id.clone(),
            trusted_origin: self.trusted_origin.clone(),
            group_id_typed: canon.clone(),
            expected_epoch: pending.expected_epoch,
            target_epoch: pending.target_epoch,
            commit_sha384: pending.commit_sha384.clone(),
            payload: payload.clone(),
        };
        let info = self.group_hkdf_info(&canon);
        let subkey = self.derive_subkey(HKDF_SALT_GROUP_PENDING_COMMIT_V1, &info)?;
        let aad = build_scoped_aad(AAD_PREFIX_GROUP_PENDING_COMMIT, &canon, &self.key_fp);
        let sealed = seal_binary_container(
            MAGIC_GROUP_PENDING_COMMIT_V1,
            &self.key_fp,
            &subkey,
            &aad,
            MAX_GROUP_PENDING_COMMIT_FILE_BYTES,
            &file,
            "mls pending commit",
            "",
        )?;
        let target = self.device_dir.join(format!("{canon}.pending.enc"));
        atomic_write_secret_file(
            &self.device_dir,
            &target,
            &format!("pcm-{canon}"),
            &sealed,
            "mls pending commit",
        )
    }

    /// Read and authenticate `<mls-state>.groups/<dev_id>/<grp_id>.pending.enc`, returning
    /// `Ok(None)` when no pending commit file exists.
    pub fn read_pending_commit(
        &self,
        channel_id: &str,
    ) -> Result<Option<ChannelPendingCommitFileV1>, MlsStateError> {
        let canon = canonical_group_id(channel_id)?;
        if !self.verify_existing_device_dir()? {
            return Ok(None);
        }
        let path = self.device_dir.join(format!("{canon}.pending.enc"));
        let Some(raw) = read_bounded_secret_file(
            &path,
            MAX_GROUP_PENDING_COMMIT_FILE_BYTES,
            "mls pending commit",
        )?
        else {
            return Ok(None);
        };
        let info = self.group_hkdf_info(&canon);
        let subkey = self.derive_subkey(HKDF_SALT_GROUP_PENDING_COMMIT_V1, &info)?;
        let aad = build_scoped_aad(AAD_PREFIX_GROUP_PENDING_COMMIT, &canon, &self.key_fp);
        match open_binary_container::<ChannelPendingCommitFileV1>(
            &raw,
            MAGIC_GROUP_PENDING_COMMIT_V1,
            &self.key_fp,
            &subkey,
            &aad,
            &path,
            "mls pending commit",
        )? {
            ContainerOpenOutcome::WrongKeyFingerprint => Err(MlsStateError::new(
                ErrorCode::InvalidInput,
                format!(
                    "mls pending commit {} key fingerprint mismatch against mls-state.enc",
                    path.display()
                ),
            )),
            ContainerOpenOutcome::Ok(f) => {
                if f.schema_version != EXTERNAL_GROUP_STORE_SCHEMA_VERSION {
                    return Err(MlsStateError::new(
                        ErrorCode::InvalidInput,
                        format!(
                            "unsupported mls pending commit schema_version {} at {}",
                            f.schema_version,
                            path.display()
                        ),
                    ));
                }
                if f.agent_id != self.agent_id
                    || f.device_id != self.device_id
                    || f.trusted_origin != self.trusted_origin
                    || f.group_id_typed != canon
                {
                    return Err(MlsStateError::new(
                        ErrorCode::InvalidInput,
                        format!(
                            "mls pending commit {} identity or group_id mismatch",
                            path.display()
                        ),
                    ));
                }
                Ok(Some(f))
            }
        }
    }

    /// Unlink `<mls-state>.groups/<dev_id>/<grp_id>.pending.enc` (+ dir `fsync`) if present.
    pub fn unlink_pending_commit(&self, channel_id: &str) -> Result<bool, MlsStateError> {
        let canon = canonical_group_id(channel_id)?;
        if !self.verify_existing_device_dir()? {
            return Ok(false);
        }
        let path = self.device_dir.join(format!("{canon}.pending.enc"));
        unlink_regular_file_if_exists(&self.device_dir, &path, "mls pending commit")
    }

    /// Reference helper for reserved reset-staging HKDF constants to guarantee compile-time
    /// alignment with the cryptographic specification.
    #[allow(
        dead_code,
        reason = "reserved for the upcoming --reset-local-state staging slice"
    )]
    pub(crate) fn reset_container_params(&self, canon_grp: &str) -> (&'static [u8; 8], &'static [u8], Vec<u8>) {
        (
            MAGIC_GROUP_RESET_V1,
            HKDF_SALT_GROUP_RESET_V1,
            build_scoped_aad(AAD_PREFIX_GROUP_RESET, canon_grp, &self.key_fp),
        )
    }
}

/// Remove ONLY the owned `<mls-state>.groups/<canonical_device_id>/` directory during
/// `hgy account delete --wipe-local` after `mls-state.enc` ownership has already been verified
/// under `.bba-mls-state.lock`. Other devices' subdirectories are left untouched.
pub(crate) fn remove_owned_device_groups_dir(
    mls_state_path: &Path,
    device_id: &str,
) -> Result<(), MlsStateError> {
    let groups_root = groups_root_dir(mls_state_path);
    if !verify_existing_dir_no_symlink(&groups_root, "mls-groups root")? {
        return Ok(());
    }
    let canon_dev = canonical_device_id(device_id)?;
    let dev_dir = groups_root.join(canon_dev);
    if !verify_existing_dir_no_symlink(&dev_dir, "mls-groups device")? {
        return Ok(());
    }
    let entries = std::fs::read_dir(&dev_dir).map_err(|e| {
        MlsStateError::new(
            ErrorCode::InternalError,
            format!("read_dir {}: {e}", dev_dir.display()),
        )
    })?;
    for entry in entries {
        let entry = entry.map_err(|e| {
            MlsStateError::new(
                ErrorCode::InternalError,
                format!("read_dir entry {}: {e}", dev_dir.display()),
            )
        })?;
        let path = entry.path();
        let meta = std::fs::symlink_metadata(&path).map_err(|e| {
            MlsStateError::new(
                ErrorCode::InternalError,
                format!("stat {}: {e}", path.display()),
            )
        })?;
        if meta.file_type().is_symlink() || !meta.file_type().is_file() {
            return Err(MlsStateError::new(
                ErrorCode::InvalidInput,
                format!(
                    "refusing to wipe non-regular or symlink entry {}",
                    path.display()
                ),
            ));
        }
        std::fs::remove_file(&path).map_err(|e| {
            MlsStateError::new(
                ErrorCode::InternalError,
                format!("remove owned mls group file {}: {e}", path.display()),
            )
        })?;
    }
    std::fs::remove_dir(&dev_dir).map_err(|e| {
        MlsStateError::new(
            ErrorCode::InternalError,
            format!("remove owned mls groups dir {}: {e}", dev_dir.display()),
        )
    })?;
    sync_parent_dir(&groups_root);
    // Remove the outer `.groups/` root only if it is now completely empty (preserving other devices).
    if std::fs::remove_dir(&groups_root).is_ok()
        && let Some(parent) = groups_root.parent().filter(|p| !p.as_os_str().is_empty())
    {
        sync_parent_dir(parent);
    }
    Ok(())
}
