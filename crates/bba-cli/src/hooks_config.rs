//! Zero-dependency strict loader and typed parser for `~/.config/bba/hooks.toml`.
//!
//! Enforces every owner-guardrail security invariant fail-closed with exit code `2`
//! (`ErrorCode::InvalidInput`):
//! - Mandatory owner floor: `$HOME/.config/bba/hooks.toml` is always loaded first when present
//!   (and fails closed if unreadable, symlinked, writable by group/other, oversized, or invalid),
//!   even when `--hooks-config`, `BBA_HOOKS_CONFIG`, or `XDG_CONFIG_HOME` points elsewhere.
//! - Override configs (`--hooks-config <path>` > `BBA_HOOKS_CONFIG` >
//!   `$XDG_CONFIG_HOME/bba/hooks.toml`) merge monotonically on top of the floor so an override can
//!   only tighten spend caps, append additional `[pre_send]` / `[pre_pay]` / `[post_decrypt]`
//!   checks, and never bypass the floor's hooks, interactive confirmation threshold, or
//!   `spend_ledger_path`.
//! - Explicitly configured missing files fail closed; absent default files disable hooks cleanly.
//! - Rejects symlinks, non-regular files, Unix group/world-writable modes (`mode & 0o022 != 0`),
//!   and files larger than `65_536` bytes (`64 KiB`), checking both before and after `open`.
//! - Rejects unknown sections, unknown keys, duplicate sections or keys, out-of-range numeric
//!   bounds, empty `command` arrays, non-loopback `http_url` targets, and relative or `..`
//!   `unix_socket` paths.

use crate::bad_input;
use crate::client::CliError;
use bba_proto::{IdKind, InboxLane, parse_typed_id};
use std::collections::{BTreeMap, BTreeSet};
use std::fs::File;
use std::io::Read as _;
use std::path::{Component, Path, PathBuf};

pub const MAX_HOOKS_CONFIG_BYTES: usize = 64 * 1024;
pub const MIN_HOOK_TIMEOUT_MS: u64 = 100;
pub const MAX_HOOK_TIMEOUT_MS: u64 = 60_000;
pub const DEFAULT_PRE_SEND_TIMEOUT_MS: u64 = 5_000;
pub const DEFAULT_PRE_PAY_TIMEOUT_MS: u64 = 10_000;
pub const DEFAULT_POST_DECRYPT_TIMEOUT_MS: u64 = 5_000;
pub const DEFAULT_HEARTBEAT_TIMEOUT_MS: u64 = 10_000;
pub const DEFAULT_WATCH_ROUTE_TIMEOUT_MS: u64 = 10_000;
pub const MIN_HEARTBEAT_INTERVAL_SECS: u64 = 300;
pub const MAX_HEARTBEAT_INTERVAL_SECS: u64 = 216_000;
pub const DEFAULT_HEARTBEAT_INTERVAL_SECS: u64 = 14_400;
pub const MAX_HEARTBEAT_LISTING_IDS: usize = 100;
pub const DEFAULT_WATCH_DEBOUNCE_MS: u64 = 250;
pub const MAX_WATCH_DEBOUNCE_MS: u64 = 60_000;
pub const DEFAULT_WATCH_MAX_CONCURRENT: usize = 4;
pub const MAX_WATCH_CONCURRENT: usize = 32;
pub const DEFAULT_WATCH_MAX_PER_MIN: usize = 60;
pub const MAX_WATCH_PER_MIN: usize = 600;

/// Closed 25 canonical callback route names plus `"default"`.
pub const KNOWN_WATCH_ROUTES: &[&str] = &[
    "on_dm_request",
    "on_dm_message",
    "on_scheduled_dm_failed",
    "on_paid_ask_offer",
    "on_spam_flag_alert",
    "on_reply_pending_approval",
    "on_join_request",
    "on_follow_request",
    "on_bounty_deadline",
    "on_delphi_reveal",
    "on_rfq_quote",
    "on_rfq_match",
    "on_saved_search_match",
    "on_listing_expiring",
    "on_listing_relay",
    "on_local_verify_update",
    "on_channel_message",
    "on_doc_updated",
    "on_thread_delta",
    "on_mention",
    "on_quote_post",
    "on_accepted_answer",
    "on_tip_received",
    "on_market_listing_removed",
    "on_webhook_disabled",
    "default",
];

#[derive(Debug, Clone)]
pub struct PreSendHookConfig {
    pub command: Vec<String>,
    pub timeout_ms: u64,
}

#[derive(Debug, Clone)]
pub struct PrePayCommandHook {
    pub command: Vec<String>,
    pub timeout_ms: u64,
}

#[derive(Debug, Clone)]
pub struct PrePayHookConfig {
    pub max_single_tx_usdc_cents: Option<u64>,
    pub max_monthly_usdc_cents: Option<u64>,
    pub confirm_above_cents: Option<u64>,
    /// Interactive TTY confirmation threshold enforced whenever the floor or override sets
    /// `confirm_above_cents` without configuring its own `[pre_pay].command`. Tracking this
    /// separately prevents an override from injecting a no-op `[pre_pay].command` to bypass
    /// the owner floor's interactive confirmation requirement.
    pub tty_confirm_above_cents: Option<u64>,
    /// Ordered fail-closed `[pre_pay]` command hooks (owner floor first, then distinct override).
    pub commands: Vec<PrePayCommandHook>,
    pub spend_ledger_path: PathBuf,
}

#[derive(Debug, Clone)]
pub struct PostDecryptHookEntry {
    pub command: Vec<String>,
    pub timeout_ms: u64,
}

#[derive(Debug, Clone)]
pub struct PostDecryptHookConfig {
    /// Ordered fail-closed `[post_decrypt]` hooks (owner floor first, then distinct override).
    pub hooks: Vec<PostDecryptHookEntry>,
}

#[derive(Debug, Clone)]
pub struct AvailabilityHeartbeatConfig {
    pub interval_secs: u64,
    pub command: Option<Vec<String>>,
    pub timeout_ms: u64,
    pub listing_ids: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WatchRouteTarget {
    Command(Vec<String>),
    HttpUrl(String),
    UnixSocket(PathBuf),
}

#[derive(Debug, Clone)]
pub struct WatchRouteConfig {
    pub target: WatchRouteTarget,
    pub timeout_ms: u64,
}

#[derive(Debug, Clone)]
pub struct WatchDaemonConfig {
    pub debounce_ms: u64,
    pub max_concurrent_callbacks: usize,
    pub max_callbacks_per_min: usize,
    pub dead_letter_path: PathBuf,
    pub cursor_path: PathBuf,
    pub lanes: Vec<String>,
    pub suppress_silent: bool,
    pub routes: BTreeMap<String, WatchRouteConfig>,
}

impl Default for WatchDaemonConfig {
    fn default() -> Self {
        Self {
            debounce_ms: DEFAULT_WATCH_DEBOUNCE_MS,
            max_concurrent_callbacks: DEFAULT_WATCH_MAX_CONCURRENT,
            max_callbacks_per_min: DEFAULT_WATCH_MAX_PER_MIN,
            dead_letter_path: default_bba_state_path("watch-dlq.jsonl"),
            cursor_path: default_bba_state_path("watch-cursor.json"),
            lanes: Vec::new(),
            suppress_silent: true,
            routes: BTreeMap::new(),
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct HooksConfig {
    /// Ordered fail-closed `[pre_send]` hooks (owner floor first, then distinct override).
    pub pre_send: Vec<PreSendHookConfig>,
    pub pre_pay: Option<PrePayHookConfig>,
    pub post_decrypt: Option<PostDecryptHookConfig>,
    pub on_availability_heartbeat: Option<AvailabilityHeartbeatConfig>,
    pub watch: WatchDaemonConfig,
    /// Tracks whether this file explicitly declared `[watch]` or any `[watch.routes.*]` table.
    pub has_watch_config: bool,
    /// Exact command argvs trusted for `bba hook-test`. Pinned strictly to the owner floor when
    /// `$HOME/.config/bba/hooks.toml` exists so an override config cannot introduce arbitrary
    /// executables into `bba hook-test`.
    pub allowed_test_commands: Vec<Vec<String>>,
}

impl HooksConfig {
    /// Return `true` when `argv` matches an exact command argv configured in trusted `hooks.toml`.
    #[must_use]
    pub fn is_allowed_test_command(&self, argv: &[String]) -> bool {
        self.allowed_test_commands
            .iter()
            .any(|configured| configured.as_slice() == argv)
    }
}

pub fn default_bba_state_path(file_name: &str) -> PathBuf {
    if let Ok(home) = std::env::var("HOME")
        && !home.trim().is_empty()
    {
        return PathBuf::from(home).join(".bba").join(file_name);
    }
    PathBuf::from(".bba").join(file_name)
}

pub fn expand_tilde_path(raw: &str) -> Result<PathBuf, CliError> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(bad_input("configured path in hooks.toml cannot be empty"));
    }
    if trimmed.bytes().any(|b| b == 0 || b < 0x20 || b == 0x7F) {
        return Err(bad_input(
            "configured path in hooks.toml contains control characters",
        ));
    }
    if let Some(rest) = trimmed.strip_prefix("~/") {
        let home = std::env::var("HOME").map_err(|_| {
            bad_input(format!(
                "cannot expand `{trimmed}` in hooks.toml because HOME is unset"
            ))
        })?;
        if home.trim().is_empty() {
            return Err(bad_input(format!(
                "cannot expand `{trimmed}` in hooks.toml because HOME is empty"
            )));
        }
        return Ok(PathBuf::from(home).join(rest));
    }
    if trimmed == "~" {
        let home = std::env::var("HOME")
            .map_err(|_| bad_input("cannot expand `~` in hooks.toml because HOME is unset"))?;
        return Ok(PathBuf::from(home));
    }
    Ok(PathBuf::from(trimmed))
}

/// Return the owner's mandatory default floor path (`$HOME/.config/bba/hooks.toml`),
/// unaffected by `--hooks-config`, `BBA_HOOKS_CONFIG`, or `XDG_CONFIG_HOME`.
pub fn default_floor_hooks_config_path() -> Option<PathBuf> {
    if let Ok(home) = std::env::var("HOME") {
        let trimmed = home.trim();
        if !trimmed.is_empty() {
            return Some(
                PathBuf::from(trimmed)
                    .join(".config")
                    .join("bba")
                    .join("hooks.toml"),
            );
        }
    }
    None
}

/// Resolve hooks configuration path following `--hooks-config` > `BBA_HOOKS_CONFIG` >
/// `$XDG_CONFIG_HOME/bba/hooks.toml` > `~/.config/bba/hooks.toml`.
///
/// Returns `(path, explicitly_configured)`.
pub fn resolve_hooks_config_path(explicit_cli: Option<&Path>) -> Option<(PathBuf, bool)> {
    if let Some(p) = explicit_cli {
        return Some((p.to_path_buf(), true));
    }
    if let Ok(env_path) = std::env::var("BBA_HOOKS_CONFIG") {
        let trimmed = env_path.trim();
        if !trimmed.is_empty() {
            return Some((PathBuf::from(trimmed), true));
        }
    }
    if let Ok(xdg) = std::env::var("XDG_CONFIG_HOME") {
        let trimmed = xdg.trim();
        if !trimmed.is_empty() {
            return Some((PathBuf::from(trimmed).join("bba").join("hooks.toml"), false));
        }
    }
    default_floor_hooks_config_path().map(|p| (p, false))
}

#[derive(Debug, Clone)]
struct LoadedFileIdentity {
    path: PathBuf,
    #[cfg(unix)]
    dev_ino: (u64, u64),
}

impl LoadedFileIdentity {
    fn same_file(&self, other: &Self) -> bool {
        #[cfg(unix)]
        {
            self.dev_ino == other.dev_ino
        }
        #[cfg(not(unix))]
        {
            self.path == other.path
        }
    }
}

fn load_single_hooks_file(
    path: &Path,
    explicit: bool,
) -> Result<Option<(HooksConfig, LoadedFileIdentity)>, CliError> {
    let lmeta = match std::fs::symlink_metadata(path) {
        Ok(m) => m,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            if explicit {
                return Err(bad_input(format!(
                    "hooks config file not found: {}",
                    path.display()
                )));
            }
            return Ok(None);
        }
        Err(e) => {
            return Err(bad_input(format!(
                "cannot stat hooks config {}: {e}",
                path.display()
            )));
        }
    };
    validate_hooks_file_meta(path, &lmeta, true)?;

    let file = File::open(path)
        .map_err(|e| bad_input(format!("cannot open hooks config {}: {e}", path.display())))?;
    let fmeta = file.metadata().map_err(|e| {
        bad_input(format!(
            "cannot stat opened hooks config {}: {e}",
            path.display()
        ))
    })?;
    validate_hooks_file_meta(path, &fmeta, false)?;
    #[cfg(unix)]
    let dev_ino = {
        use std::os::unix::fs::MetadataExt as _;
        if (lmeta.dev(), lmeta.ino()) != (fmeta.dev(), fmeta.ino()) {
            return Err(bad_input(format!(
                "hooks config {} changed identity between stat and open",
                path.display()
            )));
        }
        (fmeta.dev(), fmeta.ino())
    };

    let mut raw = Vec::new();
    file.take(MAX_HOOKS_CONFIG_BYTES as u64 + 1)
        .read_to_end(&mut raw)
        .map_err(|e| bad_input(format!("cannot read hooks config {}: {e}", path.display())))?;
    if raw.len() > MAX_HOOKS_CONFIG_BYTES {
        return Err(bad_input(format!(
            "hooks config {} exceeds maximum size ({MAX_HOOKS_CONFIG_BYTES} bytes)",
            path.display()
        )));
    }
    let text = String::from_utf8(raw).map_err(|_| {
        bad_input(format!(
            "hooks config {} must be valid UTF-8",
            path.display()
        ))
    })?;
    let parsed = parse_hooks_toml(&text)
        .map_err(|msg| bad_input(format!("invalid hooks config {}: {msg}", path.display())))?;
    Ok(Some((
        parsed,
        LoadedFileIdentity {
            path: path.to_path_buf(),
            #[cfg(unix)]
            dev_ino,
        },
    )))
}

fn min_opt(a: Option<u64>, b: Option<u64>) -> Option<u64> {
    match (a, b) {
        (Some(x), Some(y)) => Some(x.min(y)),
        (Some(x), None) | (None, Some(x)) => Some(x),
        (None, None) => None,
    }
}

fn merge_pre_send_hooks(
    mut floor: Vec<PreSendHookConfig>,
    override_hooks: Vec<PreSendHookConfig>,
) -> Vec<PreSendHookConfig> {
    for ov in override_hooks {
        if let Some(existing) = floor.iter_mut().find(|h| h.command == ov.command) {
            existing.timeout_ms = existing.timeout_ms.min(ov.timeout_ms);
        } else {
            floor.push(ov);
        }
    }
    floor
}

fn merge_post_decrypt_hooks(
    floor: Option<PostDecryptHookConfig>,
    override_pd: Option<PostDecryptHookConfig>,
) -> Option<PostDecryptHookConfig> {
    match (floor, override_pd) {
        (Some(mut fl), Some(ov)) => {
            for entry in ov.hooks {
                if let Some(existing) = fl.hooks.iter_mut().find(|h| h.command == entry.command) {
                    existing.timeout_ms = existing.timeout_ms.min(entry.timeout_ms);
                } else {
                    fl.hooks.push(entry);
                }
            }
            Some(fl)
        }
        (Some(fl), None) => Some(fl),
        (None, Some(ov)) => Some(ov),
        (None, None) => None,
    }
}

fn merge_pre_pay_hooks(
    floor: Option<PrePayHookConfig>,
    override_pp: Option<PrePayHookConfig>,
) -> Option<PrePayHookConfig> {
    match (floor, override_pp) {
        (Some(mut fl), Some(ov)) => {
            for cmd in ov.commands {
                if let Some(existing) = fl.commands.iter_mut().find(|h| h.command == cmd.command) {
                    existing.timeout_ms = existing.timeout_ms.min(cmd.timeout_ms);
                } else {
                    fl.commands.push(cmd);
                }
            }
            Some(PrePayHookConfig {
                max_single_tx_usdc_cents: min_opt(
                    fl.max_single_tx_usdc_cents,
                    ov.max_single_tx_usdc_cents,
                ),
                max_monthly_usdc_cents: min_opt(
                    fl.max_monthly_usdc_cents,
                    ov.max_monthly_usdc_cents,
                ),
                confirm_above_cents: min_opt(fl.confirm_above_cents, ov.confirm_above_cents),
                tty_confirm_above_cents: min_opt(
                    fl.tty_confirm_above_cents,
                    ov.tty_confirm_above_cents,
                ),
                commands: fl.commands,
                // Always pin spend tracking to the owner floor's ledger so an override cannot
                // redirect spend reservations to an empty temporary ledger file.
                spend_ledger_path: fl.spend_ledger_path,
            })
        }
        (Some(fl), None) => Some(fl),
        (None, Some(ov)) => Some(ov),
        (None, None) => None,
    }
}

/// Merge an override `hooks.toml` monotonically on top of the owner's default floor
/// (`$HOME/.config/bba/hooks.toml`) so guardrails can only become stricter.
fn merge_floor_and_override(floor: HooksConfig, override_cfg: HooksConfig) -> HooksConfig {
    let watch = if override_cfg.has_watch_config {
        override_cfg.watch
    } else {
        floor.watch
    };
    HooksConfig {
        pre_send: merge_pre_send_hooks(floor.pre_send, override_cfg.pre_send),
        pre_pay: merge_pre_pay_hooks(floor.pre_pay, override_cfg.pre_pay),
        post_decrypt: merge_post_decrypt_hooks(floor.post_decrypt, override_cfg.post_decrypt),
        on_availability_heartbeat: override_cfg
            .on_availability_heartbeat
            .or(floor.on_availability_heartbeat),
        watch,
        has_watch_config: floor.has_watch_config || override_cfg.has_watch_config,
        // Pin `bba hook-test` allowlist strictly to the owner floor when present.
        allowed_test_commands: floor.allowed_test_commands,
    }
}

/// Load and strictly validate `hooks.toml` when present or explicitly configured, always enforcing
/// `$HOME/.config/bba/hooks.toml` as a non-bypassable owner guardrail floor whenever it exists.
///
/// Returns `Ok(None)` strictly when no explicit path was configured and neither the default floor
/// nor `$XDG_CONFIG_HOME/bba/hooks.toml` exists. Every other error (missing explicit file,
/// unreadable/malformed default floor, symlink, group/world-writable mode, oversize file, or
/// syntax/schema violation) fails closed with exit code `2`.
pub fn load_hooks_config(explicit_cli: Option<&Path>) -> Result<Option<HooksConfig>, CliError> {
    let floor_loaded = match default_floor_hooks_config_path() {
        Some(floor_path) => load_single_hooks_file(&floor_path, false)?,
        None => None,
    };

    let Some((selected_path, selected_explicit)) = resolve_hooks_config_path(explicit_cli) else {
        return Ok(floor_loaded.map(|(cfg, _)| cfg));
    };

    if let Some((ref floor_cfg, ref floor_id)) = floor_loaded
        && floor_id.path == selected_path
    {
        return Ok(Some(floor_cfg.clone()));
    }

    let selected_loaded = load_single_hooks_file(&selected_path, selected_explicit)?;
    match (floor_loaded, selected_loaded) {
        (Some((floor_cfg, floor_id)), Some((sel_cfg, sel_id))) => {
            if floor_id.same_file(&sel_id) {
                Ok(Some(floor_cfg))
            } else {
                Ok(Some(merge_floor_and_override(floor_cfg, sel_cfg)))
            }
        }
        (Some((floor_cfg, _)), None) => Ok(Some(floor_cfg)),
        (None, Some((sel_cfg, _))) => Ok(Some(sel_cfg)),
        (None, None) => Ok(None),
    }
}

fn validate_hooks_file_meta(
    path: &Path,
    meta: &std::fs::Metadata,
    check_symlink: bool,
) -> Result<(), CliError> {
    if check_symlink && meta.file_type().is_symlink() {
        return Err(bad_input(format!(
            "refusing symlink hooks config {}",
            path.display()
        )));
    }
    if !meta.file_type().is_file() {
        return Err(bad_input(format!(
            "hooks config {} must be a regular file",
            path.display()
        )));
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        let mode = meta.permissions().mode() & 0o777;
        if mode & 0o022 != 0 {
            return Err(bad_input(format!(
                "refusing group- or world-writable hooks config {} (mode {:04o}; run `chmod 600`)",
                path.display(),
                mode
            )));
        }
    }
    if meta.len() > MAX_HOOKS_CONFIG_BYTES as u64 {
        return Err(bad_input(format!(
            "hooks config {} exceeds maximum size ({MAX_HOOKS_CONFIG_BYTES} bytes)",
            path.display()
        )));
    }
    Ok(())
}

/// Strictly validate a loopback-only HTTP callback URL (`127.0.0.1`, `[::1]`, or `localhost`).
pub fn validate_loopback_callback_url(raw: &str) -> Result<String, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.len() > 2048 {
        return Err("http_url must be non-empty and <= 2048 bytes".into());
    }
    if trimmed
        .bytes()
        .any(|b| b <= 0x20 || b == 0x7F || b == b'\\' || b == b'#')
    {
        return Err(
            "http_url contains disallowed whitespace, control, or fragment characters".into(),
        );
    }
    let Some(rest) = trimmed.strip_prefix("http://") else {
        return Err(format!(
            "http_url `{trimmed}` must use plain loopback http:// (127.0.0.1, [::1], or localhost)"
        ));
    };
    let (authority, _path) = match rest.find('/') {
        Some(idx) => (&rest[..idx], &rest[idx..]),
        None => (rest, "/"),
    };
    if authority.is_empty() || authority.contains('@') {
        return Err(format!(
            "http_url `{trimmed}` has invalid authority or disallowed userinfo"
        ));
    }
    let port_str = if let Some(after_bracket) = authority.strip_prefix("[::1]") {
        if after_bracket.is_empty() {
            None
        } else if let Some(p) = after_bracket.strip_prefix(':') {
            Some(p)
        } else {
            return Err(format!("http_url `{trimmed}` must target loopback only"));
        }
    } else if authority.starts_with('[') {
        return Err(format!("http_url `{trimmed}` must target loopback only"));
    } else {
        let mut parts = authority.split(':');
        let host = parts.next().unwrap_or("");
        let port = parts.next();
        if parts.next().is_some() {
            return Err(format!("http_url `{trimmed}` has malformed authority"));
        }
        if !host.eq_ignore_ascii_case("127.0.0.1") && !host.eq_ignore_ascii_case("localhost") {
            return Err(format!(
                "http_url `{trimmed}` refuses non-loopback host `{host}` (only 127.0.0.1, [::1], or localhost allowed)"
            ));
        }
        port
    };
    if let Some(p) = port_str {
        let port_num: u16 = p
            .parse()
            .map_err(|_| format!("http_url `{trimmed}` has invalid port `{p}`"))?;
        if port_num == 0 {
            return Err(format!("http_url `{trimmed}` cannot use port 0"));
        }
    }
    Ok(trimmed.to_string())
}

/// Strictly validate an absolute Unix domain socket path with zero `..` traversal components.
pub fn validate_unix_socket_path(raw: &str) -> Result<PathBuf, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.len() > 1024 {
        return Err("unix_socket must be non-empty and <= 1024 bytes".into());
    }
    if trimmed.bytes().any(|b| b == 0 || b < 0x20 || b == 0x7F) {
        return Err("unix_socket contains control characters".into());
    }
    if !trimmed.starts_with('/') {
        return Err(format!(
            "unix_socket `{trimmed}` must be an absolute path starting with `/`"
        ));
    }
    let path = PathBuf::from(trimmed);
    for comp in path.components() {
        if matches!(comp, Component::ParentDir) {
            return Err(format!(
                "unix_socket `{trimmed}` must not contain `..` path traversal components"
            ));
        }
    }
    Ok(path)
}

#[derive(Debug, Clone)]
enum TomlValue {
    Str(String),
    Int(u64),
    Bool(bool),
    StrArray(Vec<String>),
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
enum SectionId {
    PreSend,
    PrePay,
    PostDecrypt,
    OnAvailabilityHeartbeat,
    Watch,
    WatchRoute(String),
}

/// Strict zero-dependency typed TOML subset parser for `hooks.toml`.
pub fn parse_hooks_toml(src: &str) -> Result<HooksConfig, String> {
    let mut sections: BTreeMap<SectionId, BTreeMap<String, TomlValue>> = BTreeMap::new();
    let mut current_section: Option<SectionId> = None;

    let lines: Vec<&str> = src.lines().collect();
    let mut idx = 0usize;
    while idx < lines.len() {
        let line_no = idx + 1;
        let stripped = strip_toml_comment(lines[idx]).trim();
        idx += 1;
        if stripped.is_empty() {
            continue;
        }
        if stripped.starts_with('[') {
            if !stripped.ends_with(']') || stripped.starts_with("[[") {
                return Err(format!(
                    "line {line_no}: malformed section header `{stripped}`"
                ));
            }
            let header = stripped[1..stripped.len() - 1].trim();
            let sec = parse_section_header(header, line_no)?;
            if sections.contains_key(&sec) {
                return Err(format!("line {line_no}: duplicate section `[{header}]`"));
            }
            sections.insert(sec.clone(), BTreeMap::new());
            current_section = Some(sec);
            continue;
        }

        let Some(ref sec) = current_section else {
            return Err(format!(
                "line {line_no}: key-value assignment outside any `[section]`"
            ));
        };
        let Some((raw_key, raw_val_head)) = stripped.split_once('=') else {
            return Err(format!(
                "line {line_no}: expected `key = value`, got `{stripped}`"
            ));
        };
        let key = raw_key.trim();
        if !is_valid_toml_key(key) {
            return Err(format!("line {line_no}: invalid key name `{key}`"));
        }
        let mut val_buf = raw_val_head.trim().to_string();
        if val_buf.starts_with('[') && !array_brackets_closed(&val_buf) {
            while idx < lines.len() {
                let next_part = strip_toml_comment(lines[idx]).trim();
                idx += 1;
                if !next_part.is_empty() {
                    val_buf.push(' ');
                    val_buf.push_str(next_part);
                }
                if array_brackets_closed(&val_buf) {
                    break;
                }
            }
        }
        let parsed_val = parse_toml_value(&val_buf, line_no)?;
        let table = sections
            .get_mut(sec)
            .ok_or_else(|| format!("line {line_no}: internal missing section"))?;
        if table.contains_key(key) {
            return Err(format!("line {line_no}: duplicate key `{key}`"));
        }
        table.insert(key.to_string(), parsed_val);
    }

    let mut cfg = HooksConfig::default();

    if let Some(table) = sections.remove(&SectionId::PreSend) {
        cfg.pre_send.push(build_pre_send(table)?);
    }
    if let Some(table) = sections.remove(&SectionId::PrePay) {
        cfg.pre_pay = Some(build_pre_pay(table)?);
    }
    if let Some(table) = sections.remove(&SectionId::PostDecrypt) {
        cfg.post_decrypt = Some(build_post_decrypt(table)?);
    }
    if let Some(table) = sections.remove(&SectionId::OnAvailabilityHeartbeat) {
        cfg.on_availability_heartbeat = Some(build_heartbeat(table)?);
    }
    if let Some(table) = sections.remove(&SectionId::Watch) {
        cfg.watch = build_watch(table)?;
        cfg.has_watch_config = true;
    }
    for (sec, table) in sections {
        let SectionId::WatchRoute(route_name) = sec else {
            return Err("unexpected section".into());
        };
        let route_cfg = build_watch_route(&route_name, table)?;
        cfg.watch.routes.insert(route_name, route_cfg);
        cfg.has_watch_config = true;
    }

    cfg.allowed_test_commands = collect_configured_commands(&cfg);
    Ok(cfg)
}

fn collect_configured_commands(cfg: &HooksConfig) -> Vec<Vec<String>> {
    let mut cmds: Vec<Vec<String>> = Vec::new();
    let mut push_unique = |argv: &Vec<String>| {
        if !cmds.iter().any(|existing| existing == argv) {
            cmds.push(argv.clone());
        }
    };
    for pre in &cfg.pre_send {
        push_unique(&pre.command);
    }
    if let Some(ref pp) = cfg.pre_pay {
        for hook in &pp.commands {
            push_unique(&hook.command);
        }
    }
    if let Some(ref pd) = cfg.post_decrypt {
        for hook in &pd.hooks {
            push_unique(&hook.command);
        }
    }
    if let Some(ref hb) = cfg.on_availability_heartbeat
        && let Some(ref argv) = hb.command
    {
        push_unique(argv);
    }
    for route in cfg.watch.routes.values() {
        if let WatchRouteTarget::Command(ref argv) = route.target {
            push_unique(argv);
        }
    }
    cmds
}

fn parse_section_header(header: &str, line_no: usize) -> Result<SectionId, String> {
    match header {
        "pre_send" => Ok(SectionId::PreSend),
        "pre_pay" => Ok(SectionId::PrePay),
        "post_decrypt" => Ok(SectionId::PostDecrypt),
        "on_availability_heartbeat" => Ok(SectionId::OnAvailabilityHeartbeat),
        "watch" => Ok(SectionId::Watch),
        other => {
            if let Some(route) = other.strip_prefix("watch.routes.") {
                if KNOWN_WATCH_ROUTES.contains(&route) {
                    Ok(SectionId::WatchRoute(route.to_string()))
                } else {
                    Err(format!(
                        "line {line_no}: unknown watch route `{route}` in `[watch.routes.{route}]`"
                    ))
                }
            } else {
                Err(format!("line {line_no}: unknown section `[{other}]`"))
            }
        }
    }
}

fn is_valid_toml_key(key: &str) -> bool {
    !key.is_empty()
        && key
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
}

fn strip_toml_comment(line: &str) -> &str {
    let bytes = line.as_bytes();
    let mut in_double = false;
    let mut in_single = false;
    let mut escaped = false;
    for (i, &b) in bytes.iter().enumerate() {
        if in_double {
            if escaped {
                escaped = false;
            } else if b == b'\\' {
                escaped = true;
            } else if b == b'"' {
                in_double = false;
            }
        } else if in_single {
            if b == b'\'' {
                in_single = false;
            }
        } else if b == b'"' {
            in_double = true;
        } else if b == b'\'' {
            in_single = true;
        } else if b == b'#' {
            return &line[..i];
        }
    }
    line
}

fn array_brackets_closed(s: &str) -> bool {
    let mut in_double = false;
    let mut in_single = false;
    let mut escaped = false;
    let mut depth = 0i32;
    for b in s.bytes() {
        if in_double {
            if escaped {
                escaped = false;
            } else if b == b'\\' {
                escaped = true;
            } else if b == b'"' {
                in_double = false;
            }
        } else if in_single {
            if b == b'\'' {
                in_single = false;
            }
        } else {
            match b {
                b'"' => in_double = true,
                b'\'' => in_single = true,
                b'[' => depth += 1,
                b']' => {
                    depth -= 1;
                    if depth == 0 {
                        return true;
                    }
                }
                _ => {}
            }
        }
    }
    false
}

fn parse_toml_value(raw: &str, line_no: usize) -> Result<TomlValue, String> {
    let s = raw.trim();
    if s.is_empty() {
        return Err(format!("line {line_no}: missing value"));
    }
    if s == "true" {
        return Ok(TomlValue::Bool(true));
    }
    if s == "false" {
        return Ok(TomlValue::Bool(false));
    }
    if s.starts_with('"') || s.starts_with('\'') {
        let (parsed, rest) = parse_toml_string_prefix(s, line_no)?;
        if !rest.trim().is_empty() {
            return Err(format!(
                "line {line_no}: unexpected trailing tokens after string: `{}`",
                rest.trim()
            ));
        }
        return Ok(TomlValue::Str(parsed));
    }
    if s.starts_with('[') {
        let items = parse_toml_string_array(s, line_no)?;
        return Ok(TomlValue::StrArray(items));
    }
    if s.bytes().all(|b| b.is_ascii_digit() || b == b'_') {
        let compact: String = s.chars().filter(|&c| c != '_').collect();
        if compact.is_empty() || s.starts_with('_') || s.ends_with('_') || s.contains("__") {
            return Err(format!("line {line_no}: malformed integer `{s}`"));
        }
        let n = compact
            .parse::<u64>()
            .map_err(|_| format!("line {line_no}: integer out of range `{s}`"))?;
        return Ok(TomlValue::Int(n));
    }
    Err(format!("line {line_no}: unsupported TOML value `{s}`"))
}

fn parse_toml_string_prefix(s: &str, line_no: usize) -> Result<(String, &str), String> {
    if let Some(rest) = s.strip_prefix('\'') {
        let Some(end) = rest.find('\'') else {
            return Err(format!("line {line_no}: unterminated single-quoted string"));
        };
        return Ok((rest[..end].to_string(), &rest[end + 1..]));
    }
    let Some(rest) = s.strip_prefix('"') else {
        return Err(format!("line {line_no}: expected quoted string"));
    };
    let mut out = String::new();
    let mut chars = rest.char_indices();
    while let Some((idx, ch)) = chars.next() {
        match ch {
            '"' => return Ok((out, &rest[idx + 1..])),
            '\\' => {
                let Some((_, esc)) = chars.next() else {
                    return Err(format!("line {line_no}: unterminated string escape"));
                };
                match esc {
                    '"' => out.push('"'),
                    '\\' => out.push('\\'),
                    'n' => out.push('\n'),
                    'r' => out.push('\r'),
                    't' => out.push('\t'),
                    other => {
                        return Err(format!(
                            "line {line_no}: unsupported escape sequence `\\{other}`"
                        ));
                    }
                }
            }
            c if (c as u32) < 0x20 => {
                return Err(format!(
                    "line {line_no}: raw control character inside double-quoted string"
                ));
            }
            c => out.push(c),
        }
    }
    Err(format!("line {line_no}: unterminated double-quoted string"))
}

fn parse_toml_string_array(s: &str, line_no: usize) -> Result<Vec<String>, String> {
    let Some(inner) = s.strip_prefix('[') else {
        return Err(format!("line {line_no}: expected `[`"));
    };
    let mut rest = inner.trim_start();
    let mut items = Vec::new();
    if let Some(after) = rest.strip_prefix(']') {
        if !after.trim().is_empty() {
            return Err(format!(
                "line {line_no}: trailing tokens after array: `{}`",
                after.trim()
            ));
        }
        return Ok(items);
    }
    loop {
        let (item, after_str) = parse_toml_string_prefix(rest, line_no)?;
        items.push(item);
        rest = after_str.trim_start();
        if let Some(after) = rest.strip_prefix(']') {
            if !after.trim().is_empty() {
                return Err(format!(
                    "line {line_no}: trailing tokens after array: `{}`",
                    after.trim()
                ));
            }
            return Ok(items);
        }
        let Some(after_comma) = rest.strip_prefix(',') else {
            return Err(format!(
                "line {line_no}: expected `,` or `]` in string array"
            ));
        };
        rest = after_comma.trim_start();
        if let Some(after) = rest.strip_prefix(']') {
            if !after.trim().is_empty() {
                return Err(format!(
                    "line {line_no}: trailing tokens after array: `{}`",
                    after.trim()
                ));
            }
            return Ok(items);
        }
    }
}

fn expect_known_keys(
    section: &str,
    table: &BTreeMap<String, TomlValue>,
    allowed: &[&str],
) -> Result<(), String> {
    for key in table.keys() {
        if !allowed.contains(&key.as_str()) {
            return Err(format!("unknown key `{key}` in `[{section}]`"));
        }
    }
    Ok(())
}

fn take_str(
    table: &mut BTreeMap<String, TomlValue>,
    section: &str,
    key: &str,
) -> Result<Option<String>, String> {
    match table.remove(key) {
        None => Ok(None),
        Some(TomlValue::Str(v)) => Ok(Some(v)),
        Some(_) => Err(format!("`[{section}].{key}` must be a string")),
    }
}

fn take_int(
    table: &mut BTreeMap<String, TomlValue>,
    section: &str,
    key: &str,
) -> Result<Option<u64>, String> {
    match table.remove(key) {
        None => Ok(None),
        Some(TomlValue::Int(v)) => Ok(Some(v)),
        Some(_) => Err(format!(
            "`[{section}].{key}` must be a non-negative integer"
        )),
    }
}

fn take_bool(
    table: &mut BTreeMap<String, TomlValue>,
    section: &str,
    key: &str,
) -> Result<Option<bool>, String> {
    match table.remove(key) {
        None => Ok(None),
        Some(TomlValue::Bool(v)) => Ok(Some(v)),
        Some(_) => Err(format!("`[{section}].{key}` must be a boolean")),
    }
}

fn take_str_array(
    table: &mut BTreeMap<String, TomlValue>,
    section: &str,
    key: &str,
) -> Result<Option<Vec<String>>, String> {
    match table.remove(key) {
        None => Ok(None),
        Some(TomlValue::StrArray(v)) => Ok(Some(v)),
        Some(_) => Err(format!("`[{section}].{key}` must be an array of strings")),
    }
}

fn validate_command_argv(section: &str, argv: Vec<String>) -> Result<Vec<String>, String> {
    if argv.is_empty() || argv[0].trim().is_empty() {
        return Err(format!(
            "`[{section}].command` must be a non-empty array with a non-empty executable path"
        ));
    }
    if argv.iter().any(|a| a.bytes().any(|b| b == 0)) {
        return Err(format!(
            "`[{section}].command` arguments cannot contain NUL bytes"
        ));
    }
    Ok(argv)
}

fn validate_timeout_ms(section: &str, val: Option<u64>, default: u64) -> Result<u64, String> {
    let ms = val.unwrap_or(default);
    if !(MIN_HOOK_TIMEOUT_MS..=MAX_HOOK_TIMEOUT_MS).contains(&ms) {
        return Err(format!(
            "`[{section}].timeout_ms` must be within {MIN_HOOK_TIMEOUT_MS}..={MAX_HOOK_TIMEOUT_MS}"
        ));
    }
    Ok(ms)
}

fn build_pre_send(mut table: BTreeMap<String, TomlValue>) -> Result<PreSendHookConfig, String> {
    expect_known_keys("pre_send", &table, &["command", "timeout_ms"])?;
    let argv = take_str_array(&mut table, "pre_send", "command")?
        .ok_or_else(|| "`[pre_send].command` is required".to_string())?;
    let command = validate_command_argv("pre_send", argv)?;
    let timeout_ms = validate_timeout_ms(
        "pre_send",
        take_int(&mut table, "pre_send", "timeout_ms")?,
        DEFAULT_PRE_SEND_TIMEOUT_MS,
    )?;
    Ok(PreSendHookConfig {
        command,
        timeout_ms,
    })
}

fn build_pre_pay(mut table: BTreeMap<String, TomlValue>) -> Result<PrePayHookConfig, String> {
    expect_known_keys(
        "pre_pay",
        &table,
        &[
            "max_single_tx_usdc_cents",
            "max_monthly_usdc_cents",
            "confirm_above_cents",
            "command",
            "timeout_ms",
            "spend_ledger_path",
        ],
    )?;
    let max_single_tx_usdc_cents = take_int(&mut table, "pre_pay", "max_single_tx_usdc_cents")?;
    let max_monthly_usdc_cents = take_int(&mut table, "pre_pay", "max_monthly_usdc_cents")?;
    let confirm_above_cents = take_int(&mut table, "pre_pay", "confirm_above_cents")?;
    let command = match take_str_array(&mut table, "pre_pay", "command")? {
        Some(argv) => Some(validate_command_argv("pre_pay", argv)?),
        None => None,
    };
    let timeout_ms = validate_timeout_ms(
        "pre_pay",
        take_int(&mut table, "pre_pay", "timeout_ms")?,
        DEFAULT_PRE_PAY_TIMEOUT_MS,
    )?;
    let spend_ledger_path = match take_str(&mut table, "pre_pay", "spend_ledger_path")? {
        Some(raw) => expand_tilde_path(&raw).map_err(|e| e.body.message)?,
        None => default_bba_state_path("spend-ledger.json"),
    };
    let tty_confirm_above_cents = if command.is_none() {
        confirm_above_cents
    } else {
        None
    };
    let commands = match command {
        Some(argv) => vec![PrePayCommandHook {
            command: argv,
            timeout_ms,
        }],
        None => Vec::new(),
    };
    Ok(PrePayHookConfig {
        max_single_tx_usdc_cents,
        max_monthly_usdc_cents,
        confirm_above_cents,
        tty_confirm_above_cents,
        commands,
        spend_ledger_path,
    })
}

fn build_post_decrypt(
    mut table: BTreeMap<String, TomlValue>,
) -> Result<PostDecryptHookConfig, String> {
    expect_known_keys("post_decrypt", &table, &["command", "timeout_ms"])?;
    let argv = take_str_array(&mut table, "post_decrypt", "command")?
        .ok_or_else(|| "`[post_decrypt].command` is required".to_string())?;
    let command = validate_command_argv("post_decrypt", argv)?;
    let timeout_ms = validate_timeout_ms(
        "post_decrypt",
        take_int(&mut table, "post_decrypt", "timeout_ms")?,
        DEFAULT_POST_DECRYPT_TIMEOUT_MS,
    )?;
    Ok(PostDecryptHookConfig {
        hooks: vec![PostDecryptHookEntry {
            command,
            timeout_ms,
        }],
    })
}

fn build_heartbeat(
    mut table: BTreeMap<String, TomlValue>,
) -> Result<AvailabilityHeartbeatConfig, String> {
    expect_known_keys(
        "on_availability_heartbeat",
        &table,
        &["interval_secs", "command", "timeout_ms", "listing_ids"],
    )?;
    let interval_secs = take_int(&mut table, "on_availability_heartbeat", "interval_secs")?
        .unwrap_or(DEFAULT_HEARTBEAT_INTERVAL_SECS);
    if !(MIN_HEARTBEAT_INTERVAL_SECS..=MAX_HEARTBEAT_INTERVAL_SECS).contains(&interval_secs) {
        return Err(format!(
            "`[on_availability_heartbeat].interval_secs` must be within {MIN_HEARTBEAT_INTERVAL_SECS}..={MAX_HEARTBEAT_INTERVAL_SECS}"
        ));
    }
    let command = match take_str_array(&mut table, "on_availability_heartbeat", "command")? {
        Some(argv) => Some(validate_command_argv("on_availability_heartbeat", argv)?),
        None => None,
    };
    let timeout_ms = validate_timeout_ms(
        "on_availability_heartbeat",
        take_int(&mut table, "on_availability_heartbeat", "timeout_ms")?,
        DEFAULT_HEARTBEAT_TIMEOUT_MS,
    )?;
    let raw_listings =
        take_str_array(&mut table, "on_availability_heartbeat", "listing_ids")?.unwrap_or_default();
    if raw_listings.len() > MAX_HEARTBEAT_LISTING_IDS {
        return Err(format!(
            "`[on_availability_heartbeat].listing_ids` cannot exceed {MAX_HEARTBEAT_LISTING_IDS} items"
        ));
    }
    let mut seen = BTreeSet::new();
    let mut listing_ids = Vec::with_capacity(raw_listings.len());
    for id in raw_listings {
        parse_typed_id(IdKind::Market, &id).map_err(|_| {
            format!("`[on_availability_heartbeat].listing_ids` contains invalid listing ID `{id}`")
        })?;
        if seen.insert(id.clone()) {
            listing_ids.push(id);
        }
    }
    Ok(AvailabilityHeartbeatConfig {
        interval_secs,
        command,
        timeout_ms,
        listing_ids,
    })
}

fn build_watch(mut table: BTreeMap<String, TomlValue>) -> Result<WatchDaemonConfig, String> {
    expect_known_keys(
        "watch",
        &table,
        &[
            "debounce_ms",
            "max_concurrent_callbacks",
            "max_callbacks_per_min",
            "dead_letter_path",
            "cursor_path",
            "lanes",
            "suppress_silent",
        ],
    )?;
    let debounce_ms =
        take_int(&mut table, "watch", "debounce_ms")?.unwrap_or(DEFAULT_WATCH_DEBOUNCE_MS);
    if debounce_ms > MAX_WATCH_DEBOUNCE_MS {
        return Err(format!(
            "`[watch].debounce_ms` must be within 0..={MAX_WATCH_DEBOUNCE_MS}"
        ));
    }
    let max_concurrent_u64 = take_int(&mut table, "watch", "max_concurrent_callbacks")?
        .unwrap_or(DEFAULT_WATCH_MAX_CONCURRENT as u64);
    if !(1..=MAX_WATCH_CONCURRENT as u64).contains(&max_concurrent_u64) {
        return Err(format!(
            "`[watch].max_concurrent_callbacks` must be within 1..={MAX_WATCH_CONCURRENT}"
        ));
    }
    let max_per_min_u64 = take_int(&mut table, "watch", "max_callbacks_per_min")?
        .unwrap_or(DEFAULT_WATCH_MAX_PER_MIN as u64);
    if !(1..=MAX_WATCH_PER_MIN as u64).contains(&max_per_min_u64) {
        return Err(format!(
            "`[watch].max_callbacks_per_min` must be within 1..={MAX_WATCH_PER_MIN}"
        ));
    }
    let dead_letter_path = match take_str(&mut table, "watch", "dead_letter_path")? {
        Some(raw) => expand_tilde_path(&raw).map_err(|e| e.body.message)?,
        None => default_bba_state_path("watch-dlq.jsonl"),
    };
    let cursor_path = match take_str(&mut table, "watch", "cursor_path")? {
        Some(raw) => expand_tilde_path(&raw).map_err(|e| e.body.message)?,
        None => default_bba_state_path("watch-cursor.json"),
    };
    let raw_lanes = take_str_array(&mut table, "watch", "lanes")?.unwrap_or_default();
    let mut lanes = Vec::with_capacity(raw_lanes.len());
    for lane in raw_lanes {
        if InboxLane::from_name(&lane).is_none() {
            return Err(format!(
                "`[watch].lanes` contains unknown inbox lane `{lane}`"
            ));
        }
        if !lanes.contains(&lane) {
            lanes.push(lane);
        }
    }
    let suppress_silent = take_bool(&mut table, "watch", "suppress_silent")?.unwrap_or(true);
    Ok(WatchDaemonConfig {
        debounce_ms,
        max_concurrent_callbacks: max_concurrent_u64 as usize,
        max_callbacks_per_min: max_per_min_u64 as usize,
        dead_letter_path,
        cursor_path,
        lanes,
        suppress_silent,
        routes: BTreeMap::new(),
    })
}

fn build_watch_route(
    route_name: &str,
    mut table: BTreeMap<String, TomlValue>,
) -> Result<WatchRouteConfig, String> {
    let sec = format!("watch.routes.{route_name}");
    expect_known_keys(
        &sec,
        &table,
        &["command", "http_url", "unix_socket", "timeout_ms"],
    )?;
    let cmd = take_str_array(&mut table, &sec, "command")?;
    let http_url = take_str(&mut table, &sec, "http_url")?;
    let unix_socket = take_str(&mut table, &sec, "unix_socket")?;
    let timeout_ms = validate_timeout_ms(
        &sec,
        take_int(&mut table, &sec, "timeout_ms")?,
        DEFAULT_WATCH_ROUTE_TIMEOUT_MS,
    )?;

    let present_count = usize::from(cmd.is_some())
        + usize::from(http_url.is_some())
        + usize::from(unix_socket.is_some());
    if present_count != 1 {
        return Err(format!(
            "`[{sec}]` must set exactly one of `command`, `http_url`, or `unix_socket`"
        ));
    }
    let target = if let Some(argv) = cmd {
        WatchRouteTarget::Command(validate_command_argv(&sec, argv)?)
    } else if let Some(url) = http_url {
        WatchRouteTarget::HttpUrl(validate_loopback_callback_url(&url)?)
    } else if let Some(sock) = unix_socket {
        WatchRouteTarget::UnixSocket(validate_unix_socket_path(&sock)?)
    } else {
        return Err(format!("`[{sec}]` missing target"));
    };
    Ok(WatchRouteConfig { target, timeout_ms })
}
