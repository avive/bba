//! Run-time CLI/server version-skew detection, per-origin caching (`~/.hgy/server-versions.json`),
//! one-time `cli_outdated` warning emission, and `CLI_OUTDATED` refusal (`docs/agent-docs-site-spec.md`
//! §10.7, `docs/api-spec.md` §9).

use crate::client::CliError;
use crate::hooks_state::write_atomic_private_file;
use crate::stderr_out::{StderrLevel, emit_structured};
use bba_proto::ErrorCode;
use bba_proto::docs::docs_url;
use bba_proto::versions::{
    HEADER_HGY_LATEST, HEADER_HGY_MIN, HEADER_SERVER_VERSION, VersionSkewStatus,
    classify_cli_version, compare_semver, parse_semver,
};
use http::HeaderMap;
use serde::{Deserialize, Serialize};
use std::cmp::Ordering;
use std::collections::BTreeMap;
use std::fs;
use std::io::Read as _;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering as AtomicOrdering};
use std::time::{SystemTime, UNIX_EPOCH};

const CLI_VERSION: &str = env!("CARGO_PKG_VERSION");
const CACHE_SCHEMA_VERSION: u8 = 1;
const MAX_CACHE_BYTES: u64 = 256 * 1024;
const MAX_CACHED_ORIGINS: usize = 64;
const INSTALL_DOCS_PATH: &str = "/start/quickstart/#install-the-cli";

/// Process-wide guard ensuring the `cli_outdated` warning prints at most once per CLI invocation.
static OUTDATED_WARNED: AtomicBool = AtomicBool::new(false);

/// Process-wide guard ensuring the pre-request cached-`unsupported` live `GET /v1` recheck runs at
/// most once per CLI invocation (and never aborts a later request of a command whose first response
/// only just revealed `unsupported`).
static PRECHECKED_THIS_RUN: AtomicBool = AtomicBool::new(false);

/// Reset per-invocation version-skew guards at CLI entry.
pub(crate) fn reset_process_state() {
    OUTDATED_WARNED.store(false, AtomicOrdering::Release);
    PRECHECKED_THIS_RUN.store(false, AtomicOrdering::Release);
}

fn now_unix_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

/// One server origin's cached compatibility snapshot stored inside `~/.hgy/server-versions.json`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ServerVersionEntry {
    pub origin: String,
    pub server_version: Option<String>,
    pub hgy_latest: Option<String>,
    pub hgy_min_compatible: Option<String>,
    pub checked_at_ms: u64,
}

/// On-disk schema for `~/.hgy/server-versions.json` (`0o600`).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
struct ServerVersionsCacheFile {
    v: u8,
    #[serde(default)]
    origins: BTreeMap<String, ServerVersionEntry>,
}

/// Machine-readable `server` block emitted by `hgy version --json` (`docs/api-spec.md` §9).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ServerVersionReport {
    pub origin: String,
    pub server_version: Option<String>,
    pub hgy_latest: Option<String>,
    pub hgy_min_compatible: Option<String>,
    pub checked_at_ms: Option<u64>,
    pub status: VersionSkewStatus,
}

impl ServerVersionReport {
    pub(crate) fn unknown(origin: &str) -> Self {
        Self {
            origin: origin.to_string(),
            server_version: None,
            hgy_latest: None,
            hgy_min_compatible: None,
            checked_at_ms: None,
            status: VersionSkewStatus::Unknown,
        }
    }

    pub(crate) fn from_entry(entry: &ServerVersionEntry) -> Self {
        let status = classify_cli_version(
            CLI_VERSION,
            entry.hgy_latest.as_deref(),
            entry.hgy_min_compatible.as_deref(),
        );
        Self {
            origin: entry.origin.clone(),
            server_version: entry.server_version.clone(),
            hgy_latest: entry.hgy_latest.clone(),
            hgy_min_compatible: entry.hgy_min_compatible.clone(),
            checked_at_ms: Some(entry.checked_at_ms),
            status,
        }
    }
}

/// Validated version headers extracted from an HTTP response.
#[derive(Debug, Clone, Default)]
pub(crate) struct ExtractedVersionHeaders {
    pub(crate) server_version: Option<String>,
    pub(crate) hgy_latest: Option<String>,
    pub(crate) hgy_min_compatible: Option<String>,
}

impl ExtractedVersionHeaders {
    pub(crate) fn any_present(&self) -> bool {
        self.server_version.is_some()
            || self.hgy_latest.is_some()
            || self.hgy_min_compatible.is_some()
    }
}

fn parse_header_semver(headers: &HeaderMap, name: &'static str) -> Option<String> {
    let raw = headers.get(name)?.to_str().ok()?.trim();
    parse_semver(raw)?;
    Some(raw.to_string())
}

pub(crate) fn extract_version_headers(headers: &HeaderMap) -> ExtractedVersionHeaders {
    ExtractedVersionHeaders {
        server_version: parse_header_semver(headers, HEADER_SERVER_VERSION),
        hgy_latest: parse_header_semver(headers, HEADER_HGY_LATEST),
        hgy_min_compatible: parse_header_semver(headers, HEADER_HGY_MIN),
    }
}

fn cache_path() -> Option<PathBuf> {
    let home = std::env::var_os("HOME").filter(|h| !h.is_empty())?;
    Some(
        PathBuf::from(home)
            .join(".hgy")
            .join("server-versions.json"),
    )
}

fn read_cache_from(path: &Path) -> ServerVersionsCacheFile {
    let Ok(meta) = fs::symlink_metadata(path) else {
        return ServerVersionsCacheFile {
            v: CACHE_SCHEMA_VERSION,
            origins: BTreeMap::new(),
        };
    };
    if meta.file_type().is_symlink() || !meta.file_type().is_file() || meta.len() > MAX_CACHE_BYTES
    {
        return ServerVersionsCacheFile {
            v: CACHE_SCHEMA_VERSION,
            origins: BTreeMap::new(),
        };
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        if meta.permissions().mode() & 0o022 != 0 {
            return ServerVersionsCacheFile {
                v: CACHE_SCHEMA_VERSION,
                origins: BTreeMap::new(),
            };
        }
    }
    let Ok(f) = fs::File::open(path) else {
        return ServerVersionsCacheFile {
            v: CACHE_SCHEMA_VERSION,
            origins: BTreeMap::new(),
        };
    };
    let mut raw = Vec::new();
    if f.take(MAX_CACHE_BYTES + 1).read_to_end(&mut raw).is_err()
        || raw.len() as u64 > MAX_CACHE_BYTES
    {
        return ServerVersionsCacheFile {
            v: CACHE_SCHEMA_VERSION,
            origins: BTreeMap::new(),
        };
    }
    serde_json::from_slice::<ServerVersionsCacheFile>(&raw)
        .ok()
        .filter(|c| c.v == CACHE_SCHEMA_VERSION)
        .unwrap_or_else(|| ServerVersionsCacheFile {
            v: CACHE_SCHEMA_VERSION,
            origins: BTreeMap::new(),
        })
}

fn upsert_cache_entry(entry: ServerVersionEntry) {
    let Some(path) = cache_path() else {
        return;
    };
    let mut cache = read_cache_from(&path);
    cache.v = CACHE_SCHEMA_VERSION;
    cache.origins.insert(entry.origin.clone(), entry);
    while cache.origins.len() > MAX_CACHED_ORIGINS {
        let oldest_key = cache
            .origins
            .iter()
            .min_by_key(|(k, v)| (v.checked_at_ms, (*k).as_str()))
            .map(|(k, _)| k.clone());
        match oldest_key {
            Some(k) => {
                cache.origins.remove(&k);
            }
            None => break,
        }
    }
    if let Ok(mut bytes) = serde_json::to_vec_pretty(&cache) {
        bytes.push(b'\n');
        let _ = write_atomic_private_file(&path, &bytes);
    }
}

/// Read the cached compatibility report for `origin` without touching the network.
pub(crate) fn cached_report_for_origin(origin: &str) -> ServerVersionReport {
    let Some(path) = cache_path() else {
        return ServerVersionReport::unknown(origin);
    };
    let cache = read_cache_from(&path);
    match cache.origins.get(origin) {
        Some(entry) => ServerVersionReport::from_entry(entry),
        None => ServerVersionReport::unknown(origin),
    }
}

/// Claim the process-wide pre-request check slot and report whether `origin` is currently cached
/// as `unsupported` (requiring a single live `GET /v1` recheck before sending the business
/// request).
pub(crate) fn should_live_recheck_before_request(origin: &str) -> bool {
    if PRECHECKED_THIS_RUN.swap(true, AtomicOrdering::AcqRel) {
        return false;
    }
    cached_report_for_origin(origin).status == VersionSkewStatus::Unsupported
}

/// Emit the once-per-process `cli_outdated` warning line when this `hgy` is older than the server's
/// advertised `Hgy-Latest-Version` (or `Hgy-Min-Version` when `Hgy-Latest-Version` was omitted).
pub(crate) fn maybe_emit_outdated_warning_once(
    origin: &str,
    hgy_latest: Option<&str>,
    hgy_min: Option<&str>,
) {
    let status = classify_cli_version(CLI_VERSION, hgy_latest, hgy_min);
    if !matches!(
        status,
        VersionSkewStatus::Outdated | VersionSkewStatus::Unsupported
    ) {
        return;
    }
    let message = if let Some(latest) = hgy_latest
        && compare_semver(CLI_VERSION, latest) == Some(Ordering::Less)
    {
        format!("hgy {CLI_VERSION} is older than hgy {latest}, the latest for {origin}")
    } else if let Some(min) = hgy_min
        && compare_semver(CLI_VERSION, min) == Some(Ordering::Less)
    {
        format!("hgy {CLI_VERSION} is older than hgy {min}, the minimum required by {origin}")
    } else {
        return;
    };
    if OUTDATED_WARNED.swap(true, AtomicOrdering::AcqRel) {
        return;
    }
    let install_url = docs_url(INSTALL_DOCS_PATH);
    let hint = format!("upgrade: {install_url}; check with hgy version --check --json");
    let plain = format!("warning: {message} ({hint})");
    emit_structured(
        StderrLevel::Warn,
        Some("cli_outdated"),
        &message,
        Some(&hint),
        &plain,
    );
}

/// Observe version headers from any non-redirect HTTP response already received by `hgy`
/// (zero extra requests): update `~/.hgy/server-versions.json` when any valid version header is
/// present, and emit at most one `cli_outdated` warning per process when behind.
pub(crate) fn observe_response_headers(origin: &str, headers: &HeaderMap) {
    let extracted = extract_version_headers(headers);
    if !extracted.any_present() {
        return;
    }
    let entry = ServerVersionEntry {
        origin: origin.to_string(),
        server_version: extracted.server_version,
        hgy_latest: extracted.hgy_latest,
        hgy_min_compatible: extracted.hgy_min_compatible,
        checked_at_ms: now_unix_ms(),
    };
    maybe_emit_outdated_warning_once(
        origin,
        entry.hgy_latest.as_deref(),
        entry.hgy_min_compatible.as_deref(),
    );
    upsert_cache_entry(entry);
}

/// Persist the result of an explicit `GET /v1` version probe (`hgy version --check` or the
/// pre-request live recheck). When `overwrite_when_absent` is `true` (e.g. a `2xx` response from
/// an older server that emits no version headers), the cached entry is replaced with `None` fields
/// so stale `unsupported` status clears back to `unknown`.
pub(crate) fn record_explicit_probe(
    origin: &str,
    headers: &HeaderMap,
    overwrite_when_absent: bool,
) -> (ServerVersionReport, bool) {
    let extracted = extract_version_headers(headers);
    let any_present = extracted.any_present();
    if !any_present && !overwrite_when_absent {
        return (cached_report_for_origin(origin), false);
    }
    let entry = ServerVersionEntry {
        origin: origin.to_string(),
        server_version: extracted.server_version,
        hgy_latest: extracted.hgy_latest,
        hgy_min_compatible: extracted.hgy_min_compatible,
        checked_at_ms: now_unix_ms(),
    };
    let report = ServerVersionReport::from_entry(&entry);
    upsert_cache_entry(entry);
    (report, any_present)
}

/// Construct the deterministic CLI-local `CLI_OUTDATED` refusal error (exit `2`, `retryable: false`,
/// `doc_url: {DOCS_ORIGIN}/errors/cli-outdated/`).
pub(crate) fn cli_outdated_error(
    origin: &str,
    hgy_min: &str,
    hgy_latest: Option<&str>,
) -> CliError {
    let install_url = docs_url(INSTALL_DOCS_PATH);
    let target = hgy_latest.unwrap_or(hgy_min);
    let mut err = CliError::local(
        ErrorCode::CliOutdated,
        format!("hgy {CLI_VERSION} is older than hgy {hgy_min}, the minimum required by {origin}"),
    );
    err.body.hint = Some(format!(
        "upgrade hgy to {target} or later: {install_url}; check with hgy version --check --json"
    ));
    err
}
