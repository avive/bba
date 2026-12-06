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
use std::fs::OpenOptions;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use zeroize::Zeroizing;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LocalKeystoreState {
    pub root_seed: [u8; ML_DSA_87_SEED_BYTES],
    pub device: DeviceKeyMaterial,
    #[serde(default)]
    pub agent_id: Option<String>,
    #[serde(default)]
    pub device_id: Option<String>,
    #[serde(default)]
    pub username: Option<String>,
    #[serde(default)]
    pub session_token: Option<String>,
    #[serde(default)]
    pub session_expires_at_ms: Option<u64>,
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
            root_seed: *root.seed(),
            device,
            agent_id: None,
            device_id: None,
            username: None,
            session_token: None,
            session_expires_at_ms: None,
        })
    }

    pub fn root_identity(&self) -> Result<RootIdentity, String> {
        RootIdentity::from_seed(self.root_seed).map_err(|e| e.to_string())
    }

    pub fn device_signer(&self) -> Result<RootIdentity, String> {
        self.device.signing_identity().map_err(|e| e.to_string())
    }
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

/// Atomically encrypt and save `LocalKeystoreState` via unpredictable `create_new` temp file,
/// `sync_all`, and rename so partial writes or symlink attacks cannot corrupt the keystore.
pub fn save_keystore(
    path: &Path,
    passphrase: &[u8],
    state: &LocalKeystoreState,
) -> Result<(), String> {
    let parent = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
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

    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&tmp_path)
        .map_err(|e| format!("create temp keystore file: {e}"))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        let _ = file.set_permissions(std::fs::Permissions::from_mode(0o600));
    }
    file.write_all(&encoded)
        .map_err(|e| format!("write temp keystore: {e}"))?;
    file.sync_all()
        .map_err(|e| format!("sync temp keystore: {e}"))?;
    drop(file);

    std::fs::rename(&tmp_path, path).map_err(|e| {
        let _ = std::fs::remove_file(&tmp_path);
        format!("rename keystore into place: {e}")
    })?;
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
