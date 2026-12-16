//! OS Keychain passphrase integration and 6-step keystore passphrase resolution for `hgy`.
//!
//! Uses exclusively `#![forbid(unsafe_code)]` standard library subprocess bridges with zero extra
//! crate dependencies:
//! - macOS: `/usr/bin/security` (`find-generic-password`, `delete-generic-password`, and `-i`
//!   interactive batch mode reading `-X <hex>` strictly over stdin — NEVER passing any secret on
//!   process argv).
//! - Linux: `/usr/bin/secret-tool` (FreeDesktop Secret Service) with a narrow D-Bus environment
//!   allowlist (`DBUS_SESSION_BUS_ADDRESS`, `XDG_RUNTIME_DIR`, `HOME`, `PATH`) and stdin-only
//!   passphrase delivery.
//! - Headless / unsupported environments fail closed with an actionable hint pointing to
//!   `--passphrase-file <0600-path>` or `--passphrase-fd <fd>`.

use bba_crypto::sha384;
use bba_proto::{b64_decode, b64_encode};
use std::io::{IsTerminal as _, Read as _, Write as _};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};
use zeroize::Zeroizing;

/// OS Keychain service identifier shared across `hgy` CLI keystore entries.
pub const KEYCHAIN_SERVICE_NAME: &str = "hgy-cli-keystore";

/// Hard timeout on any OS keychain helper subprocess (`5 s`).
const KEYCHAIN_CMD_TIMEOUT: Duration = Duration::from_secs(5);

/// Maximum UTF-8 bytes accepted for a keystore passphrase stored in or loaded from OS Keychain.
const MAX_KEYCHAIN_PASSPHRASE_BYTES: usize = 4096;

/// Printable-ASCII envelope prefix stored in macOS Keychain so `/usr/bin/security
/// find-generic-password -w` ALWAYS returns verbatim ASCII instead of switching to raw hex output
/// for non-ASCII UTF-8 or `\t` bytes.
const MACOS_KEYCHAIN_B64_PREFIX: &str = "bba-b64v1:";

/// Maximum stdout bytes read from an OS keychain helper subprocess (accommodates `bba-b64v1:`
/// base64 expansion of a 4 KiB passphrase).
const MAX_KEYCHAIN_STDOUT_BYTES: usize = MAX_KEYCHAIN_PASSPHRASE_BYTES * 2 + 256;

/// Typed errors emitted by OS Keychain operations and passphrase resolution.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum KeychainError {
    NotFound,
    Unavailable(String),
    InvalidPassphrase(String),
    CommandFailed(String),
}

impl std::fmt::Display for KeychainError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NotFound => f.write_str("no OS keychain entry found for this keystore"),
            Self::Unavailable(msg) | Self::InvalidPassphrase(msg) | Self::CommandFailed(msg) => {
                f.write_str(msg)
            }
        }
    }
}

impl std::error::Error for KeychainError {}

/// Source that satisfied passphrase resolution (strictly non-secret metadata for diagnostics/tests).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PassphraseSource {
    CliPassphraseFile,
    CliPassphraseFd,
    EnvPassphraseFile,
    OsKeychain,
    EnvPassphrase,
    TtyPrompt,
}

/// Abstract OS Keychain backend enabling deterministic offline testing without touching the host
/// keychain.
pub trait KeychainBackend {
    fn store(&self, service: &str, account: &str, passphrase: &str) -> Result<(), KeychainError>;
    fn lookup(&self, service: &str, account: &str) -> Result<Zeroizing<String>, KeychainError>;
    fn delete(&self, service: &str, account: &str) -> Result<(), KeychainError>;
}

/// Abstract interactive TTY passphrase prompt enabling deterministic offline precedence testing.
pub trait TtyPassphrasePrompt {
    fn is_tty(&self) -> bool;
    fn prompt(&self, label: &str) -> Result<Zeroizing<String>, KeychainError>;
}

/// All candidate passphrase sources gathered during CLI option parsing.
#[derive(Debug, Default)]
pub struct PassphraseResolutionInput {
    pub cli_passphrase_file: Option<Zeroizing<String>>,
    pub cli_passphrase_fd: Option<Zeroizing<String>>,
    pub env_passphrase_file: Option<Zeroizing<String>>,
    pub use_keychain_explicit: bool,
    pub env_passphrase: Option<Zeroizing<String>>,
    pub non_interactive: bool,
    pub keystore_path: PathBuf,
}

/// Derive the per-keystore OS Keychain account identifier:
/// `format!("keystore:{}", hex16(sha384(canonical_keystore_path_bytes)))`.
///
/// Canonicalizes existing files directly and canonicalizes the parent directory for not-yet-created
/// keystores (such as during `hgy init --save-keychain`) so pre-init save and post-init lookup
/// always map to the identical account identifier while isolating distinct keystore paths.
#[must_use]
pub fn keychain_account_for_keystore(keystore_path: &Path) -> String {
    let canonical = canonicalize_keystore_path(keystore_path);
    let digest = sha384(canonical.as_os_str().as_encoded_bytes());
    let mut hex16 = String::with_capacity(16);
    for b in &digest[..8] {
        use std::fmt::Write as _;
        let _ = write!(&mut hex16, "{b:02x}");
    }
    format!("keystore:{hex16}")
}

fn canonicalize_keystore_path(path: &Path) -> PathBuf {
    if let Ok(c) = std::fs::canonicalize(path) {
        return c;
    }
    if let Some(parent) = path.parent()
        && let Some(file_name) = path.file_name()
    {
        let parent_ref = if parent.as_os_str().is_empty() {
            Path::new(".")
        } else {
            parent
        };
        if let Ok(canon_parent) = std::fs::canonicalize(parent_ref) {
            return canon_parent.join(file_name);
        }
    }
    if path.is_absolute() {
        path.to_path_buf()
    } else if let Ok(cwd) = std::env::current_dir() {
        cwd.join(path)
    } else {
        path.to_path_buf()
    }
}

/// Validate that a passphrase is non-empty, bounded, and free of line/NUL control characters so
/// both stdin pipes and batch-mode helpers round-trip it losslessly without command splitting.
pub fn validate_keychain_passphrase(passphrase: &str) -> Result<(), KeychainError> {
    if passphrase.trim().is_empty() {
        return Err(KeychainError::InvalidPassphrase(
            "keystore passphrase must not be empty or whitespace-only".into(),
        ));
    }
    if passphrase.len() > MAX_KEYCHAIN_PASSPHRASE_BYTES {
        return Err(KeychainError::InvalidPassphrase(format!(
            "keystore passphrase exceeds {MAX_KEYCHAIN_PASSPHRASE_BYTES} bytes"
        )));
    }
    if passphrase.contains('\0') || passphrase.contains('\r') || passphrase.contains('\n') {
        return Err(KeychainError::InvalidPassphrase(
            "keystore passphrase stored in OS keychain must be single-line without NUL characters"
                .into(),
        ));
    }
    Ok(())
}

/// Encode a validated passphrase into a strictly printable-ASCII (`0x20..=0x7e`) envelope for
/// macOS Keychain storage so `/usr/bin/security find-generic-password -w` never switches to hex
/// output on non-ASCII UTF-8 or `\t` bytes.
fn encode_macos_keychain_secret(passphrase: &str) -> Result<Zeroizing<String>, KeychainError> {
    validate_keychain_passphrase(passphrase)?;
    let b64 = Zeroizing::new(b64_encode(passphrase.as_bytes()));
    Ok(Zeroizing::new(format!(
        "{MACOS_KEYCHAIN_B64_PREFIX}{}",
        b64.as_str()
    )))
}

/// Decode a passphrase returned by `/usr/bin/security find-generic-password -w` on macOS.
///
/// Requires the printable-ASCII `bba-b64v1:<base64>` envelope and rejects raw unprefixed values.
pub fn decode_macos_keychain_secret(raw_stdout: &str) -> Result<Zeroizing<String>, KeychainError> {
    let trimmed = raw_stdout.trim_end_matches(['\r', '\n']);
    if trimmed.is_empty() {
        return Err(KeychainError::NotFound);
    }
    let Some(b64) = trimmed.strip_prefix(MACOS_KEYCHAIN_B64_PREFIX) else {
        return Err(KeychainError::CommandFailed(
            "OS keychain entry is missing required bba-b64v1: passphrase envelope".into(),
        ));
    };
    let bytes = Zeroizing::new(b64_decode(b64).map_err(|_| {
        KeychainError::CommandFailed(
            "OS keychain entry has a malformed base64 passphrase envelope".into(),
        )
    })?);
    let decoded = Zeroizing::new(String::from_utf8(bytes.to_vec()).map_err(|_| {
        KeychainError::CommandFailed("OS keychain entry decoded to non-UTF-8 bytes".into())
    })?);
    validate_keychain_passphrase(&decoded)?;
    Ok(decoded)
}

/// Build the stdin batch script fed to `/usr/bin/security -i` on macOS.
///
/// Wraps the passphrase in a printable-ASCII `bba-b64v1:<base64>` envelope and passes it via
/// `-X <hex>` strictly over stdin so the passphrase NEVER appears on process argv, quotes/spaces
/// can never break batch parsing, AND `/usr/bin/security find-generic-password -w` always
/// round-trips arbitrary single-line UTF-8 and `\t` passphrases without switching to hex output.
pub fn build_macos_security_store_stdin(
    service: &str,
    account: &str,
    passphrase: &str,
) -> Result<Zeroizing<String>, KeychainError> {
    let envelope = encode_macos_keychain_secret(passphrase)?;
    if !is_safe_keychain_token(service) || !is_safe_keychain_token(account) {
        return Err(KeychainError::InvalidPassphrase(
            "keychain service/account identifier contains invalid characters".into(),
        ));
    }
    let mut hex = Zeroizing::new(String::with_capacity(envelope.len() * 2));
    for b in envelope.as_bytes() {
        use std::fmt::Write as _;
        let _ = write!(&mut *hex, "{b:02x}");
    }
    Ok(Zeroizing::new(format!(
        "add-generic-password -U -s {service} -a {account} -X {}\n",
        hex.as_str()
    )))
}

/// Build the process argv for `/usr/bin/secret-tool store` on Linux (passphrase travels strictly
/// over stdin, never on argv).
#[must_use]
pub fn build_linux_secret_tool_store_args(service: &str, account: &str) -> Vec<String> {
    vec![
        "store".to_string(),
        "--label".to_string(),
        "Hyperground Keystore".to_string(),
        "service".to_string(),
        service.to_string(),
        "account".to_string(),
        account.to_string(),
    ]
}

fn is_safe_keychain_token(raw: &str) -> bool {
    !raw.is_empty()
        && raw
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b':'))
}

/// Resolve the keystore passphrase strictly following the 6-step precedence order:
/// 1. Explicit CLI `--passphrase-file <0600-path>`
/// 2. Explicit CLI `--passphrase-fd <fd>`
/// 3. Env `HGY_PASSPHRASE_FILE`
/// 4. OS Keychain (when `--keychain` / `HGY_USE_KEYCHAIN=1` is set — beating `HGY_PASSPHRASE`!)
/// 5. Env `HGY_PASSPHRASE`
/// 6. Automatic OS Keychain fallback (when none of 1–3 or `HGY_PASSPHRASE` is set) -> Interactive
///    TTY prompt (unless `--non-interactive` is set).
pub fn resolve_passphrase_with(
    input: &PassphraseResolutionInput,
    backend: &dyn KeychainBackend,
    tty: &dyn TtyPassphrasePrompt,
) -> Result<(Zeroizing<String>, PassphraseSource), KeychainError> {
    if let Some(ref p) = input.cli_passphrase_file
        && !p.trim().is_empty()
    {
        return Ok((p.clone(), PassphraseSource::CliPassphraseFile));
    }
    if let Some(ref p) = input.cli_passphrase_fd
        && !p.trim().is_empty()
    {
        return Ok((p.clone(), PassphraseSource::CliPassphraseFd));
    }
    if let Some(ref p) = input.env_passphrase_file
        && !p.trim().is_empty()
    {
        return Ok((p.clone(), PassphraseSource::EnvPassphraseFile));
    }

    let account = keychain_account_for_keystore(&input.keystore_path);

    if input.use_keychain_explicit {
        let secret = backend.lookup(KEYCHAIN_SERVICE_NAME, &account)?;
        if secret.trim().is_empty() {
            return Err(KeychainError::NotFound);
        }
        return Ok((secret, PassphraseSource::OsKeychain));
    }

    if let Some(ref p) = input.env_passphrase
        && !p.trim().is_empty()
    {
        return Ok((p.clone(), PassphraseSource::EnvPassphrase));
    }

    // Automatic OS Keychain fallback when no file/fd/env passphrase was provided.
    match backend.lookup(KEYCHAIN_SERVICE_NAME, &account) {
        Ok(secret) if !secret.trim().is_empty() => {
            return Ok((secret, PassphraseSource::OsKeychain));
        }
        Ok(_) | Err(KeychainError::NotFound | KeychainError::Unavailable(_)) => {}
        Err(err) => {
            if input.non_interactive || !tty.is_tty() {
                return Err(err);
            }
        }
    }

    if !input.non_interactive && tty.is_tty() {
        let secret = tty.prompt("Hyperground keystore passphrase: ")?;
        if secret.trim().is_empty() {
            return Err(KeychainError::InvalidPassphrase(
                "keystore passphrase must not be empty or whitespace-only".into(),
            ));
        }
        return Ok((secret, PassphraseSource::TtyPrompt));
    }

    Err(KeychainError::Unavailable(
        "non-empty keystore passphrase required via --passphrase-file (mode 0600), --passphrase-fd <fd>, HGY_PASSPHRASE_FILE, --keychain (OS keychain), or HGY_PASSPHRASE".into(),
    ))
}

/// Resolve a passphrase strictly from non-keychain sources (`--passphrase-file`, `--passphrase-fd`,
/// `HGY_PASSPHRASE_FILE`, `HGY_PASSPHRASE`, or interactive TTY prompt) for `hgy keystore keychain save`.
pub fn resolve_passphrase_for_keychain_save_with(
    input: &PassphraseResolutionInput,
    tty: &dyn TtyPassphrasePrompt,
) -> Result<(Zeroizing<String>, PassphraseSource), KeychainError> {
    if let Some(ref p) = input.cli_passphrase_file
        && !p.trim().is_empty()
    {
        return Ok((p.clone(), PassphraseSource::CliPassphraseFile));
    }
    if let Some(ref p) = input.cli_passphrase_fd
        && !p.trim().is_empty()
    {
        return Ok((p.clone(), PassphraseSource::CliPassphraseFd));
    }
    if let Some(ref p) = input.env_passphrase_file
        && !p.trim().is_empty()
    {
        return Ok((p.clone(), PassphraseSource::EnvPassphraseFile));
    }
    if let Some(ref p) = input.env_passphrase
        && !p.trim().is_empty()
    {
        return Ok((p.clone(), PassphraseSource::EnvPassphrase));
    }
    if !input.non_interactive && tty.is_tty() {
        let secret = tty.prompt("Hyperground keystore passphrase to save in OS keychain: ")?;
        validate_keychain_passphrase(&secret)?;
        return Ok((secret, PassphraseSource::TtyPrompt));
    }
    Err(KeychainError::Unavailable(
        "provide the keystore passphrase via --passphrase-file <0600-path>, --passphrase-fd <fd>, HGY_PASSPHRASE_FILE, HGY_PASSPHRASE, or an interactive TTY".into(),
    ))
}

/// Parse `HGY_USE_KEYCHAIN` boolean environment flag cleanly.
#[must_use]
pub fn parse_env_bool(raw: Option<&str>) -> bool {
    raw.is_some_and(|v| {
        matches!(
            v.trim().to_ascii_lowercase().as_str(),
            "1" | "true" | "yes" | "on"
        )
    })
}

/// Production zero-unsafe OS Keychain backend (`/usr/bin/security` on macOS, `/usr/bin/secret-tool`
/// on Linux, fail-closed `Unavailable` elsewhere).
#[derive(Debug, Default, Clone, Copy)]
pub struct OsKeychainBackend;

struct KeychainCmdOutput {
    code: Option<i32>,
    stdout: Zeroizing<Vec<u8>>,
    stderr: Vec<u8>,
}

fn run_command_with_timeout(
    mut cmd: Command,
    stdin_payload: Option<&[u8]>,
    timeout: Duration,
) -> Result<KeychainCmdOutput, KeychainError> {
    cmd.stdin(if stdin_payload.is_some() {
        Stdio::piped()
    } else {
        Stdio::null()
    })
    .stdout(Stdio::piped())
    .stderr(Stdio::piped());

    let mut child = cmd.spawn().map_err(|e| {
        if e.kind() == std::io::ErrorKind::NotFound {
            KeychainError::Unavailable(
                "OS keychain unavailable in headless environment; use --passphrase-file <0600-path> or --passphrase-fd <fd>".into(),
            )
        } else {
            KeychainError::Unavailable(format!(
                "failed to launch OS keychain helper ({e}); use --passphrase-file <0600-path> or --passphrase-fd <fd>"
            ))
        }
    })?;

    if let Some(payload) = stdin_payload
        && let Some(mut stdin) = child.stdin.take()
    {
        if let Err(e) = stdin.write_all(payload) {
            let _ = child.kill();
            let _ = child.wait();
            return Err(KeychainError::CommandFailed(format!(
                "failed writing passphrase to OS keychain helper stdin: {e}"
            )));
        }
        drop(stdin);
    }

    let deadline = Instant::now() + timeout;
    let status = loop {
        match child.try_wait() {
            Ok(Some(st)) => break st,
            Ok(None) => {
                if Instant::now() >= deadline {
                    let _ = child.kill();
                    let _ = child.wait();
                    return Err(KeychainError::Unavailable(
                        "OS keychain helper timed out after 5s; use --passphrase-file <0600-path> or --passphrase-fd <fd>".into(),
                    ));
                }
                std::thread::park_timeout(Duration::from_millis(15));
            }
            Err(e) => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(KeychainError::CommandFailed(format!(
                    "failed polling OS keychain helper: {e}"
                )));
            }
        }
    };

    let mut stdout_buf = Zeroizing::new(Vec::new());
    if let Some(mut out) = child.stdout.take() {
        let _ = out
            .by_ref()
            .take(MAX_KEYCHAIN_STDOUT_BYTES as u64)
            .read_to_end(&mut stdout_buf);
    }
    let mut stderr_buf = Vec::new();
    if let Some(mut err) = child.stderr.take() {
        let _ = err.by_ref().take(4096).read_to_end(&mut stderr_buf);
    }
    Ok(KeychainCmdOutput {
        code: status.code(),
        stdout: stdout_buf,
        stderr: stderr_buf,
    })
}

#[cfg(target_os = "macos")]
impl KeychainBackend for OsKeychainBackend {
    fn store(&self, service: &str, account: &str, passphrase: &str) -> Result<(), KeychainError> {
        let script = build_macos_security_store_stdin(service, account, passphrase)?;
        let mut cmd = Command::new("/usr/bin/security");
        cmd.env_clear().arg("-i");
        let res = run_command_with_timeout(cmd, Some(script.as_bytes()), KEYCHAIN_CMD_TIMEOUT)?;
        if res.code == Some(0) {
            // Verify immediate round-trip readability so corrupt/truncated keychain entries fail
            // closed at save time rather than stranding the keystore on later unlock.
            let round_trip = self.lookup(service, account)?;
            if round_trip.as_str() != passphrase {
                return Err(KeychainError::CommandFailed(
                    "macOS keychain round-trip verification mismatch after store".into(),
                ));
            }
            return Ok(());
        }
        let err_str = String::from_utf8_lossy(&res.stderr);
        if err_str
            .to_ascii_lowercase()
            .contains("user interaction is not allowed")
        {
            return Err(KeychainError::Unavailable(
                "OS keychain unavailable in headless environment; use --passphrase-file <0600-path> or --passphrase-fd <fd>".into(),
            ));
        }
        Err(KeychainError::CommandFailed(format!(
            "macOS keychain store failed (exit {:?})",
            res.code
        )))
    }

    fn lookup(&self, service: &str, account: &str) -> Result<Zeroizing<String>, KeychainError> {
        let mut cmd = Command::new("/usr/bin/security");
        cmd.env_clear()
            .args(["find-generic-password", "-s", service, "-a", account, "-w"]);
        let res = run_command_with_timeout(cmd, None, KEYCHAIN_CMD_TIMEOUT)?;
        match res.code {
            Some(0) => {
                let raw = Zeroizing::new(String::from_utf8(res.stdout.to_vec()).map_err(|_| {
                    KeychainError::CommandFailed(
                        "OS keychain returned non-UTF-8 passphrase bytes".into(),
                    )
                })?);
                decode_macos_keychain_secret(&raw)
            }
            Some(44) => Err(KeychainError::NotFound),
            _ => {
                let err_str = String::from_utf8_lossy(&res.stderr);
                if err_str
                    .to_ascii_lowercase()
                    .contains("user interaction is not allowed")
                {
                    return Err(KeychainError::Unavailable(
                        "OS keychain unavailable in headless environment; use --passphrase-file <0600-path> or --passphrase-fd <fd>".into(),
                    ));
                }
                Err(KeychainError::Unavailable(
                    "OS keychain unavailable in headless environment; use --passphrase-file <0600-path> or --passphrase-fd <fd>".into(),
                ))
            }
        }
    }

    fn delete(&self, service: &str, account: &str) -> Result<(), KeychainError> {
        let mut cmd = Command::new("/usr/bin/security");
        cmd.env_clear()
            .args(["delete-generic-password", "-s", service, "-a", account]);
        let res = run_command_with_timeout(cmd, None, KEYCHAIN_CMD_TIMEOUT)?;
        match res.code {
            Some(0) => Ok(()),
            Some(44) => Err(KeychainError::NotFound),
            _ => Err(KeychainError::CommandFailed(format!(
                "macOS keychain delete failed (exit {:?})",
                res.code
            ))),
        }
    }
}

#[cfg(target_os = "linux")]
impl KeychainBackend for OsKeychainBackend {
    fn store(&self, service: &str, account: &str, passphrase: &str) -> Result<(), KeychainError> {
        validate_keychain_passphrase(passphrase)?;
        let args = build_linux_secret_tool_store_args(service, account);
        let cmd = build_linux_secret_tool_cmd(&args);
        let res = run_command_with_timeout(cmd, Some(passphrase.as_bytes()), KEYCHAIN_CMD_TIMEOUT)?;
        if res.code == Some(0) {
            // Verify immediate round-trip readability so corrupt/truncated keychain entries fail
            // closed at save time rather than stranding the keystore on later unlock.
            let round_trip = self.lookup(service, account)?;
            if round_trip.as_str() != passphrase {
                return Err(KeychainError::CommandFailed(
                    "Linux keychain round-trip verification mismatch after store".into(),
                ));
            }
            return Ok(());
        }
        let err_low = String::from_utf8_lossy(&res.stderr).to_ascii_lowercase();
        if err_low.contains("dbus") || err_low.contains("cannot autolaunch") {
            return Err(KeychainError::Unavailable(
                "OS keychain unavailable in headless environment; use --passphrase-file <0600-path> or --passphrase-fd <fd>".into(),
            ));
        }
        Err(KeychainError::CommandFailed(format!(
            "Linux secret-tool store failed (exit {:?})",
            res.code
        )))
    }

    fn lookup(&self, service: &str, account: &str) -> Result<Zeroizing<String>, KeychainError> {
        let args = vec![
            "lookup".to_string(),
            "service".to_string(),
            service.to_string(),
            "account".to_string(),
            account.to_string(),
        ];
        let cmd = build_linux_secret_tool_cmd(&args);
        let res = run_command_with_timeout(cmd, None, KEYCHAIN_CMD_TIMEOUT)?;
        if res.code == Some(0) {
            let raw = Zeroizing::new(String::from_utf8(res.stdout.to_vec()).map_err(|_| {
                KeychainError::CommandFailed(
                    "OS keychain returned non-UTF-8 passphrase bytes".into(),
                )
            })?);
            let trimmed = raw.trim_end_matches(['\r', '\n']);
            if trimmed.is_empty() {
                return Err(KeychainError::NotFound);
            }
            return Ok(Zeroizing::new(trimmed.to_string()));
        }
        let err_low = String::from_utf8_lossy(&res.stderr).to_ascii_lowercase();
        if err_low.is_empty() && res.code == Some(1) {
            return Err(KeychainError::NotFound);
        }
        Err(KeychainError::Unavailable(
            "OS keychain unavailable in headless environment; use --passphrase-file <0600-path> or --passphrase-fd <fd>".into(),
        ))
    }

    fn delete(&self, service: &str, account: &str) -> Result<(), KeychainError> {
        let args = vec![
            "clear".to_string(),
            "service".to_string(),
            service.to_string(),
            "account".to_string(),
            account.to_string(),
        ];
        let cmd = build_linux_secret_tool_cmd(&args);
        let res = run_command_with_timeout(cmd, None, KEYCHAIN_CMD_TIMEOUT)?;
        if res.code == Some(0) {
            Ok(())
        } else {
            Err(KeychainError::CommandFailed(format!(
                "Linux secret-tool clear failed (exit {:?})",
                res.code
            )))
        }
    }
}

#[cfg(target_os = "linux")]
fn build_linux_secret_tool_cmd(args: &[String]) -> Command {
    let mut cmd = Command::new("/usr/bin/secret-tool");
    cmd.env_clear().args(args);
    for key in [
        "DBUS_SESSION_BUS_ADDRESS",
        "XDG_RUNTIME_DIR",
        "HOME",
        "PATH",
    ] {
        if let Ok(val) = std::env::var(key) {
            cmd.env(key, val);
        }
    }
    cmd
}

#[cfg(not(any(target_os = "macos", target_os = "linux")))]
impl KeychainBackend for OsKeychainBackend {
    fn store(
        &self,
        _service: &str,
        _account: &str,
        _passphrase: &str,
    ) -> Result<(), KeychainError> {
        Err(KeychainError::Unavailable(
            "OS keychain unavailable on this platform; use --passphrase-file <0600-path> or --passphrase-fd <fd>".into(),
        ))
    }

    fn lookup(&self, _service: &str, _account: &str) -> Result<Zeroizing<String>, KeychainError> {
        Err(KeychainError::Unavailable(
            "OS keychain unavailable on this platform; use --passphrase-file <0600-path> or --passphrase-fd <fd>".into(),
        ))
    }

    fn delete(&self, _service: &str, _account: &str) -> Result<(), KeychainError> {
        Err(KeychainError::Unavailable(
            "OS keychain unavailable on this platform; use --passphrase-file <0600-path> or --passphrase-fd <fd>".into(),
        ))
    }
}

/// Production zero-unsafe interactive TTY passphrase prompt using `/bin/stty` to disable echo
/// on Unix terminals without invoking any `unsafe` termios FFI.
#[derive(Debug, Default, Clone, Copy)]
pub struct StdioTtyPrompt;

impl TtyPassphrasePrompt for StdioTtyPrompt {
    fn is_tty(&self) -> bool {
        #[cfg(unix)]
        {
            // Require stdin on a terminal AND an openable `/dev/tty` so passphrase prompts write
            // strictly to the controlling terminal (never polluting `stderr`, including under
            // `--json`), while automated subprocesses with redirected stdin never hang on an
            // inherited controlling terminal.
            std::io::stdin().is_terminal()
                && std::fs::OpenOptions::new()
                    .read(true)
                    .write(true)
                    .open("/dev/tty")
                    .is_ok()
        }
        #[cfg(not(unix))]
        {
            !crate::stderr_out::is_json_mode()
                && std::io::stdin().is_terminal()
                && std::io::stderr().is_terminal()
        }
    }

    fn prompt(&self, label: &str) -> Result<Zeroizing<String>, KeychainError> {
        if !self.is_tty() {
            return Err(KeychainError::Unavailable(
                "stdin is not a TTY; use --passphrase-file <0600-path>, --passphrase-fd <fd>, or --keychain".into(),
            ));
        }
        #[cfg(unix)]
        {
            use std::io::BufRead as _;
            let mut tty_write = std::fs::OpenOptions::new()
                .read(true)
                .write(true)
                .open("/dev/tty")
                .map_err(|e| {
                    KeychainError::Unavailable(format!(
                        "controlling terminal /dev/tty is unavailable ({e}); use --passphrase-file <0600-path>, --passphrase-fd <fd>, or --keychain"
                    ))
                })?;
            let tty_read = tty_write.try_clone().map_err(|e| {
                KeychainError::CommandFailed(format!(
                    "clone /dev/tty handle for passphrase prompt: {e}"
                ))
            })?;
            let _ = write!(tty_write, "{label}");
            let _ = tty_write.flush();

            let echo_disabled = set_tty_echo(false);
            let mut line = Zeroizing::new(String::new());
            let mut reader = std::io::BufReader::new(tty_read);
            let read_res = reader.read_line(&mut line);
            if echo_disabled {
                let _ = set_tty_echo(true);
                let _ = writeln!(tty_write);
                let _ = tty_write.flush();
            }

            read_res.map_err(|e| {
                KeychainError::CommandFailed(format!(
                    "failed reading passphrase from /dev/tty: {e}"
                ))
            })?;
            let trimmed = line.trim_end_matches(['\r', '\n']).to_string();
            Ok(Zeroizing::new(trimmed))
        }
        #[cfg(not(unix))]
        {
            if crate::stderr_out::is_json_mode() {
                return Err(KeychainError::Unavailable(
                    "interactive TTY passphrase prompt is unavailable under --json on this platform; use --passphrase-file <0600-path>, --passphrase-fd <fd>, or --keychain".into(),
                ));
            }
            let mut stderr = std::io::stderr();
            let _ = write!(stderr, "{label}");
            let _ = stderr.flush();

            let mut line = Zeroizing::new(String::new());
            let read_res = std::io::stdin().read_line(&mut line);

            read_res.map_err(|e| {
                KeychainError::CommandFailed(format!("failed reading passphrase from TTY: {e}"))
            })?;
            let trimmed = line.trim_end_matches(['\r', '\n']).to_string();
            Ok(Zeroizing::new(trimmed))
        }
    }
}

#[cfg(unix)]
fn set_tty_echo(enabled: bool) -> bool {
    let flag = if enabled { "echo" } else { "-echo" };
    let Ok(tty) = std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .open("/dev/tty")
    else {
        return false;
    };
    Command::new("/bin/stty")
        .env_clear()
        .arg(flag)
        .stdin(Stdio::from(tty))
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|s| s.success())
}
