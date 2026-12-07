//! Argon2id + AES-256-GCM encrypted local CLI keystore with durable atomic file writes.
//!
//! Stores the agent's Root ML-DSA-87 seed, this host's independent Device Key bundle
//! (`ML-DSA-87` + `PQ-HPKE`), and current short-lived Bearer device session token.
//! Private key material never leaves the host; temp files use unpredictable names with
//! `create_new(true)` and `sync_all()` before atomic rename.

use bba_crypto::{
    open_keystore, random_bytes, seal_keystore, DeviceKeyMaterial, RootIdentity, SealedKeystore,
    ML_DSA_87_SEED_BYTES,
};
use bba_proto::CipherSuiteId;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fs::OpenOptions;
use std::io::{Read as _, Write as _};
use std::path::{Path, PathBuf};
use zeroize::{Zeroize as _, Zeroizing};

const MAX_PASSPHRASE_FILE_BYTES: u64 = 4096;

/// Per-RFQ ephemeral PQ-HPKE private key stored encrypted inside `LocalKeystoreState`
/// so buyer CLI `bba rfq post` never reuses its long-lived device HPKE key across RFQs
/// and `bba inbox` decrypts incoming masked quotes by `context_id` (`rfq_...`).
#[derive(Clone, Serialize, Deserialize)]
pub struct EphemeralRfqKey {
    pub cipher_suite: CipherSuiteId,
    pub private_key: Vec<u8>,
    pub expires_at_ms: u64,
}

impl Drop for EphemeralRfqKey {
    fn drop(&mut self) {
        self.private_key.zeroize();
    }
}

impl std::fmt::Debug for EphemeralRfqKey {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("EphemeralRfqKey")
            .field("cipher_suite", &self.cipher_suite)
            .field("private_key", &"<redacted>")
            .field("expires_at_ms", &self.expires_at_ms)
            .finish()
    }
}

#[derive(Clone, Serialize, Deserialize)]
pub struct LocalKeystoreState {
    /// Optional local copy of the 32-byte ML-DSA-87 Root seed. High-security laptops may
    /// strip this to `None` after enrolling Device #1 and keep the Root seed strictly offline.
    #[serde(default)]
    pub root_seed: Option<[u8; ML_DSA_87_SEED_BYTES]>,
    pub device: DeviceKeyMaterial,
    #[serde(default)]
    pub agent_id: Option<String>,
    #[serde(default)]
    pub device_id: Option<String>,
    #[serde(default)]
    pub username: Option<String>,
    #[serde(default)]
    session_token: Option<String>,
    #[serde(default)]
    session_expires_at_ms: Option<u64>,
    /// Normalized issuing server origin (`scheme://host[:port]`) binding the cached Bearer
    /// session so changing `--server` / `BBA_SERVER` never leaks credentials to another origin.
    #[serde(default)]
    session_origin: Option<String>,
    /// Persistent trusted server origin (`scheme://host[:port]`) binding this keystore's
    /// device identity independently of short-lived session state so expired or legacy
    /// keystores never silently authenticate against an untrusted `--server` origin.
    #[serde(default)]
    trusted_origin: Option<String>,
    /// Per-RFQ ephemeral PQ-HPKE private keys keyed by typed `rfq_...` ID.
    #[serde(default)]
    rfq_ephemeral_keys: BTreeMap<String, EphemeralRfqKey>,
}

impl Drop for LocalKeystoreState {
    fn drop(&mut self) {
        if let Some(seed) = self.root_seed.as_mut() {
            seed.zeroize();
        }
        if let Some(tok) = self.session_token.as_mut() {
            tok.zeroize();
        }
        self.rfq_ephemeral_keys.clear();
    }
}

impl std::fmt::Debug for LocalKeystoreState {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("LocalKeystoreState")
            .field("has_root_seed", &self.root_seed.is_some())
            .field("device", &self.device)
            .field("agent_id", &self.agent_id)
            .field("device_id", &self.device_id)
            .field("username", &self.username)
            .field("has_session_token", &self.session_token.is_some())
            .field("session_expires_at_ms", &self.session_expires_at_ms)
            .field("session_origin", &self.session_origin)
            .field("trusted_origin", &self.trusted_origin)
            .field("rfq_ephemeral_key_count", &self.rfq_ephemeral_keys.len())
            .finish()
    }
}

/// Normalize a BBA server base URL to its origin (`scheme://host[:port]`) for credential scoping.
pub fn normalize_server_origin(server_url: &str) -> String {
    let trimmed = server_url.trim().trim_end_matches('/');
    if let Some((scheme, rest)) = trimmed.split_once("://") {
        let authority = rest.split('/').next().unwrap_or(rest);
        format!("{}://{}", scheme.to_ascii_lowercase(), authority.to_ascii_lowercase())
    } else {
        trimmed.to_ascii_lowercase()
    }
}

impl LocalKeystoreState {
    pub fn generate(device_label: impl Into<String>) -> Result<Self, String> {
        let root = RootIdentity::generate().map_err(|e| e.to_string())?;
        let device = DeviceKeyMaterial::generate(
            device_label,
            CipherSuiteId::HpkeXwingChaCha20Poly1305,
        )
        .map_err(|e| e.to_string())?;
        Ok(Self {
            root_seed: Some(*root.seed()),
            device,
            agent_id: None,
            device_id: None,
            username: None,
            session_token: None,
            session_expires_at_ms: None,
            session_origin: None,
            trusted_origin: None,
            rfq_ephemeral_keys: BTreeMap::new(),
        })
    }

    /// Store a per-RFQ ephemeral PQ-HPKE private key keyed by typed `rfq_...` ID,
    /// pruning expired RFQ keys automatically when the map grows.
    pub fn store_rfq_key(
        &mut self,
        rfq_id: String,
        cipher_suite: CipherSuiteId,
        private_key: Vec<u8>,
        expires_at_ms: u64,
        now_ms: u64,
    ) {
        if self.rfq_ephemeral_keys.len() >= 128 {
            self.rfq_ephemeral_keys
                .retain(|_, v| v.expires_at_ms > now_ms);
        }
        self.rfq_ephemeral_keys.insert(
            rfq_id,
            EphemeralRfqKey {
                cipher_suite,
                private_key,
                expires_at_ms,
            },
        );
    }

    /// Look up the ephemeral PQ-HPKE private key for a specific `rfq_...` context ID.
    pub fn rfq_private_key(&self, rfq_id: &str) -> Option<(CipherSuiteId, &[u8])> {
        self.rfq_ephemeral_keys
            .get(rfq_id)
            .map(|k| (k.cipher_suite, k.private_key.as_slice()))
    }

    /// Return the keystore's bound server origin, falling back to `session_origin` for
    /// keystores persisted before `trusted_origin` was stored separately.
    pub fn effective_trusted_origin(&self) -> Option<&str> {
        self.trusted_origin
            .as_deref()
            .or(self.session_origin.as_deref())
    }

    /// Fail closed unless this keystore is explicitly bound to `server_url`'s normalized
    /// origin. Prevents both cross-origin Bearer replay and silent Device ML-DSA-87
    /// challenge signing against a different or untrusted `--server` / `BBA_SERVER`.
    pub fn ensure_trusted_origin(&self, server_url: &str) -> Result<(), String> {
        let target = normalize_server_origin(server_url);
        let Some(bound) = self.effective_trusted_origin() else {
            return Err(
                "legacy keystore has no bound server origin; run `bba trust-origin --server <url>` to bind it explicitly"
                    .into(),
            );
        };
        if bound != target {
            return Err(format!(
                "refusing to authenticate keystore bound to `{bound}` against different server origin `{target}`"
            ));
        }
        Ok(())
    }

    /// Explicitly bind (or with `force = true`, rebind) this keystore's trusted server
    /// origin and purge any cached session minted for another or unbound origin.
    pub fn bind_trusted_origin(&mut self, server_url: &str, force: bool) -> Result<String, String> {
        let target = normalize_server_origin(server_url);
        if let Some(existing) = self.effective_trusted_origin()
            && existing != target
            && !force
        {
            return Err(format!(
                "keystore is already bound to `{existing}`; pass --force to rebind to `{target}`"
            ));
        }
        self.trusted_origin = Some(target.clone());
        if self.session_origin.as_deref() != Some(target.as_str()) {
            if let Some(old) = self.session_token.as_mut() {
                old.zeroize();
            }
            self.session_token = None;
            self.session_expires_at_ms = None;
            self.session_origin = None;
        }
        Ok(target)
    }

    /// Verify that a keystore is either unbound (initial setup) or already bound to
    /// `server_url`'s normalized origin, refusing silent rebinding during `bba signup` / `bba verify`.
    pub fn ensure_can_bind_origin(&self, server_url: &str) -> Result<(), String> {
        let target = normalize_server_origin(server_url);
        if let Some(existing) = self.effective_trusted_origin()
            && existing != target
        {
            return Err(format!(
                "keystore is already bound to `{existing}`; run `bba trust-origin --server {server_url} --force` before rebinding to `{target}`"
            ));
        }
        Ok(())
    }

    /// Persist a freshly minted Bearer session bound strictly to `server_url`'s normalized origin.
    /// Sets `trusted_origin` only when unbound; callers must never silently rebind an already-bound origin.
    pub fn set_session(&mut self, server_url: &str, token: String, expires_at_ms: u64) {
        if let Some(old) = self.session_token.as_mut() {
            old.zeroize();
        }
        let origin = normalize_server_origin(server_url);
        self.session_token = Some(token);
        self.session_expires_at_ms = Some(expires_at_ms);
        self.session_origin = Some(origin.clone());
        if self.trusted_origin.is_none() {
            self.trusted_origin = Some(origin);
        }
    }

    /// Clear and zeroize any cached Bearer session token while preserving agent/device
    /// identity and the persistent `trusted_origin` server binding.
    pub fn clear_session(&mut self) {
        if self.trusted_origin.is_none() {
            self.trusted_origin = self.session_origin.take();
        } else {
            self.session_origin = None;
        }
        if let Some(old) = self.session_token.as_mut() {
            old.zeroize();
        }
        self.session_token = None;
        self.session_expires_at_ms = None;
    }

    /// Return the cached Bearer session token ONLY when this keystore is explicitly bound
    /// to `server_url`'s normalized origin and the cached token has >5 s remaining lifetime.
    ///
    /// - Returns `Err(...)` if the keystore is unbound (legacy) OR bound to a DIFFERENT
    ///   origin (preventing both Bearer leakage and silent challenge re-auth to another origin).
    /// - Returns `Ok(None)` when the keystore IS bound to `server_url` and simply needs
    ///   a fresh device session via `/v1/auth/challenge`.
    pub fn valid_session_for_origin(
        &self,
        server_url: &str,
        now_ms: u64,
    ) -> Result<Option<&str>, String> {
        self.ensure_trusted_origin(server_url)?;
        let Some(tok) = self.session_token.as_deref() else {
            return Ok(None);
        };
        let target = normalize_server_origin(server_url);
        if self.session_origin.as_deref() != Some(target.as_str()) {
            return Ok(None);
        }
        if self
            .session_expires_at_ms
            .is_some_and(|exp| exp > now_ms.saturating_add(5_000))
        {
            Ok(Some(tok))
        } else {
            Ok(None)
        }
    }

    pub fn root_identity(&self) -> Result<RootIdentity, String> {
        let seed = self
            .root_seed
            .ok_or_else(|| "Root seed is stored offline and not present in this device keystore".to_string())?;
        RootIdentity::from_seed(seed).map_err(|e| e.to_string())
    }

    pub fn device_signer(&self) -> Result<RootIdentity, String> {
        self.device.signing_identity().map_err(|e| e.to_string())
    }
}

/// Load a headless keystore passphrase from a regular `0o600` file, refusing symlinks,
/// FIFOs/directories, TOCTOU swaps, oversize files, group/world-readable modes, or blank text.
pub fn read_passphrase_file(path: &Path) -> Result<String, String> {
    let link_meta = std::fs::symlink_metadata(path)
        .map_err(|e| format!("stat passphrase file {}: {e}", path.display()))?;
    if link_meta.file_type().is_symlink() {
        return Err(format!(
            "refusing symlink passphrase file {}",
            path.display()
        ));
    }
    if !link_meta.file_type().is_file() {
        return Err(format!(
            "passphrase path {} must be a regular file",
            path.display()
        ));
    }
    let file = std::fs::File::open(path)
        .map_err(|e| format!("open passphrase file {}: {e}", path.display()))?;
    let meta = file
        .metadata()
        .map_err(|e| format!("fstat passphrase file {}: {e}", path.display()))?;
    if !meta.file_type().is_file() {
        return Err(format!(
            "passphrase path {} must be a regular file",
            path.display()
        ));
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::{MetadataExt as _, PermissionsExt as _};
        if meta.dev() != link_meta.dev() || meta.ino() != link_meta.ino() {
            return Err(format!(
                "passphrase file {} changed during open",
                path.display()
            ));
        }
        let mode = meta.permissions().mode() & 0o777;
        if mode & 0o177 != 0 {
            return Err(format!(
                "refusing insecure passphrase file {} (mode {:04o}; expected 0600)",
                path.display(),
                mode
            ));
        }
    }
    if meta.len() > MAX_PASSPHRASE_FILE_BYTES {
        return Err(format!(
            "passphrase file {} exceeds maximum size ({MAX_PASSPHRASE_FILE_BYTES} bytes)",
            path.display()
        ));
    }
    let mut raw = Zeroizing::new(String::new());
    file.take(MAX_PASSPHRASE_FILE_BYTES + 1)
        .read_to_string(&mut raw)
        .map_err(|e| format!("read passphrase file {}: {e}", path.display()))?;
    if raw.len() as u64 > MAX_PASSPHRASE_FILE_BYTES {
        return Err(format!(
            "passphrase file {} exceeds maximum size ({MAX_PASSPHRASE_FILE_BYTES} bytes)",
            path.display()
        ));
    }
    let trimmed = raw.trim_end_matches(['\r', '\n']).to_string();
    if trimmed.trim().is_empty() {
        return Err("passphrase file must not be empty or whitespace-only".into());
    }
    Ok(trimmed)
}

pub fn default_keystore_path() -> PathBuf {
    if let Ok(p) = std::env::var("BBA_KEYSTORE")
        && !p.trim().is_empty()
    {
        return PathBuf::from(p);
    }
    let home = std::env::var("HOME").unwrap_or_else(|_| ".".into());
    PathBuf::from(home).join(".bba").join("keystore.json")
}

/// Helper writing a sealed keystore into an unpredictable sibling temp file created
/// directly at `0o600` (zero open-to-chmod race) with `sync_all()` and automatic cleanup.
fn write_temp_keystore(
    parent: &Path,
    passphrase: &[u8],
    state: &LocalKeystoreState,
) -> Result<PathBuf, String> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt as _;
        if !parent.exists() {
            std::fs::DirBuilder::new()
                .recursive(true)
                .mode(0o700)
                .create(parent)
                .map_err(|e| format!("create keystore dir: {e}"))?;
        }
    }
    #[cfg(not(unix))]
    std::fs::create_dir_all(parent).map_err(|e| format!("create keystore dir: {e}"))?;

    let plain_json = Zeroizing::new(
        serde_json::to_vec(state).map_err(|e| format!("serialize keystore state: {e}"))?,
    );
    let sealed = seal_keystore(passphrase, &plain_json).map_err(|e| e.to_string())?;
    let encoded =
        serde_json::to_vec_pretty(&sealed).map_err(|e| format!("serialize sealed keystore: {e}"))?;

    let rand_suffix = random_bytes::<8>().map_err(|e| e.to_string())?;
    let mut hex = String::with_capacity(16);
    for b in rand_suffix {
        use std::fmt::Write as _;
        let _ = write!(&mut hex, "{b:02x}");
    }
    let tmp_path = parent.join(format!(".bba-keystore-{hex}.tmp"));

    let mut open_opts = OpenOptions::new();
    open_opts.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt as _;
        open_opts.mode(0o600);
    }
    let mut file = open_opts
        .open(&tmp_path)
        .map_err(|e| format!("create temp keystore file: {e}"))?;
    if let Err(e) = file.write_all(&encoded) {
        drop(file);
        let _ = std::fs::remove_file(&tmp_path);
        return Err(format!("write temp keystore: {e}"));
    }
    if let Err(e) = file.sync_all() {
        drop(file);
        let _ = std::fs::remove_file(&tmp_path);
        return Err(format!("sync temp keystore: {e}"));
    }
    drop(file);
    Ok(tmp_path)
}

/// Best-effort fsync of the parent directory so directory-entry updates (`hard_link` / `rename`)
/// survive sudden power loss on POSIX filesystems.
fn sync_parent_dir(parent: &Path) {
    if let Ok(dir) = std::fs::File::open(parent) {
        let _ = dir.sync_all();
    }
}

/// Atomically create a brand-new keystore WITHOUT replacing any existing file.
///
/// Used by `bba init` so accidentally re-running setup can never overwrite and permanently
/// destroy an existing ML-DSA-87 Root identity seed.
pub fn create_keystore_new(
    path: &Path,
    passphrase: &[u8],
    state: &LocalKeystoreState,
) -> Result<(), String> {
    if path.exists() {
        return Err(format!(
            "keystore already exists at {} (refusing to overwrite existing Root identity; pass --force to replace)",
            path.display()
        ));
    }
    let parent = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    let tmp_path = write_temp_keystore(parent, passphrase, state)?;

    // `hard_link` atomically fails with `AlreadyExists` if another process created `path`
    // concurrently — unlike `rename`, it NEVER silently replaces an existing keystore.
    let link_res = std::fs::hard_link(&tmp_path, path);
    let _ = std::fs::remove_file(&tmp_path);
    match link_res {
        Ok(()) => {
            sync_parent_dir(parent);
            Ok(())
        }
        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => Err(format!(
            "keystore already exists at {} (refusing to overwrite existing Root identity; pass --force to replace)",
            path.display()
        )),
        Err(e) => Err(format!("link new keystore into place: {e}")),
    }
}

/// Atomically encrypt and save updates to an existing `LocalKeystoreState` via unpredictable
/// `create_new` temp file, `sync_all`, atomic `rename`, and parent-directory `sync_all`.
pub fn save_keystore(
    path: &Path,
    passphrase: &[u8],
    state: &LocalKeystoreState,
) -> Result<(), String> {
    let parent = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    let tmp_path = write_temp_keystore(parent, passphrase, state)?;

    std::fs::rename(&tmp_path, path).map_err(|e| {
        let _ = std::fs::remove_file(&tmp_path);
        format!("rename keystore into place: {e}")
    })?;
    sync_parent_dir(parent);
    Ok(())
}

pub fn load_keystore(path: &Path, passphrase: &[u8]) -> Result<LocalKeystoreState, String> {
    let raw = std::fs::read(path)
        .map_err(|e| format!("read keystore {}: {e} (run `bba init` first)", path.display()))?;
    let sealed: SealedKeystore =
        serde_json::from_slice(&raw).map_err(|e| format!("parse sealed keystore: {e}"))?;
    let plain = Zeroizing::new(open_keystore(passphrase, &sealed).map_err(|e| e.to_string())?);
    serde_json::from_slice(&plain).map_err(|e| format!("parse keystore payload: {e}"))
}
