//! `bba-docgen`: builds the BBA docs site's generated reference from source
//! (docs/agent-docs-site-spec.md §8). Not published; run from the `open/` workspace.

pub mod catalog;
pub mod machine;
pub mod openapi;
pub mod overlays;
pub mod planned;
pub mod render;
pub mod schema_docs;
pub mod schemas;
pub mod vectors;
pub mod versions;

use std::fs;
use std::path::Path;

fn validate_version_str(raw: &str, source: &str) -> Result<String, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty()
        || trimmed
            .bytes()
            .any(|b| b.is_ascii_whitespace() || b.is_ascii_control())
    {
        return Err(format!("invalid server version `{raw}` from {source}"));
    }
    Ok(trimmed.to_string())
}

fn parse_workspace_package_version(cargo_toml: &str) -> Option<String> {
    let mut in_workspace_package = false;
    for line in cargo_toml.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        if trimmed.starts_with('[') {
            in_workspace_package = trimmed == "[workspace.package]";
            continue;
        }
        if !in_workspace_package {
            continue;
        }
        if let Some(rest) = trimmed.strip_prefix("version") {
            let rest = rest.trim_start();
            if let Some(val) = rest.strip_prefix('=') {
                let val = val.split('#').next().unwrap_or_default().trim();
                if let Some(quoted) = val.strip_prefix('"').and_then(|s| s.strip_suffix('"'))
                    && !quoted.is_empty()
                {
                    return Some(quoted.to_string());
                }
            }
        }
    }
    None
}

/// Resolves the `bba-server` release version to stamp into generated OpenAPI and `versions.json`
/// independently of the `open/` workspace (`hgy` CLI) version:
/// 1. Explicit `--server-version <ver>` CLI argument.
/// 2. `BBA_SERVER_VERSION` environment variable (when non-empty).
/// 3. Parent server workspace `[workspace.package] version` in `../../Cargo.toml` when running
///    inside the full server repository checkout (`../../crates/bba-server/Cargo.toml` exists).
/// 4. Committed `generated/versions.json` `api.server_version` (for standalone `open/` checkouts),
///    falling back to this crate's version if no committed file exists yet.
pub fn resolve_server_version(explicit: Option<&str>, docs_site: &Path) -> Result<String, String> {
    if let Some(raw) = explicit {
        return validate_version_str(raw, "--server-version");
    }
    if let Ok(raw) = std::env::var("BBA_SERVER_VERSION")
        && !raw.trim().is_empty()
    {
        return validate_version_str(&raw, "BBA_SERVER_VERSION");
    }
    let parent_cargo = docs_site.join("../../Cargo.toml");
    let server_crate_cargo = docs_site.join("../../crates/bba-server/Cargo.toml");
    if parent_cargo.is_file() && server_crate_cargo.is_file() {
        let text = fs::read_to_string(&parent_cargo)
            .map_err(|e| format!("read {}: {e}", parent_cargo.display()))?;
        let ver = parse_workspace_package_version(&text).ok_or_else(|| {
            format!(
                "missing [workspace.package] version in {}",
                parent_cargo.display()
            )
        })?;
        return validate_version_str(&ver, &parent_cargo.display().to_string());
    }
    let committed_versions = docs_site.join("generated/versions.json");
    if let Ok(text) = fs::read_to_string(&committed_versions)
        && let Ok(parsed) = serde_json::from_str::<serde_json::Value>(&text)
        && let Some(ver) = parsed["api"]["server_version"].as_str()
        && !ver.trim().is_empty()
    {
        return validate_version_str(ver, &committed_versions.display().to_string());
    }
    Ok(env!("CARGO_PKG_VERSION").to_string())
}
