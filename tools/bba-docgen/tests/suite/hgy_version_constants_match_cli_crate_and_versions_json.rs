//! Contract (`docs/agent-docs-site-spec.md` §10.7): `bba_proto::versions::{HGY_LATEST,
//! HGY_MIN_COMPATIBLE}` are the single source of truth shared by `bba-server` response headers
//! and `generated/versions.json` (`cli.*`), and `HGY_LATEST` MUST match the `hgy` crate version.

use bba_proto::versions::{HGY_LATEST, HGY_MIN_COMPATIBLE, compare_semver};
use serde_json::json;
use std::cmp::Ordering;
use std::path::PathBuf;

fn extract_package_version(cargo_toml: &str) -> Option<String> {
    let mut in_package = false;
    for raw_line in cargo_toml.lines() {
        let line = raw_line.trim();
        if line.starts_with('[') {
            in_package = line == "[package]";
            continue;
        }
        if !in_package {
            continue;
        }
        if let Some(rest) = line.strip_prefix("version") {
            let rest = rest.trim_start();
            if let Some(val) = rest.strip_prefix('=') {
                let trimmed = val.trim().trim_matches('"');
                if !trimmed.is_empty() {
                    return Some(trimmed.to_string());
                }
            }
        }
    }
    None
}

#[test]
fn hgy_version_constants_match_cli_crate_and_versions_json() {
    let hgy_cargo_path =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../crates/bba-cli/Cargo.toml");
    let hgy_cargo =
        std::fs::read_to_string(&hgy_cargo_path).expect("read crates/bba-cli/Cargo.toml");
    let hgy_crate_version =
        extract_package_version(&hgy_cargo).expect("parse [package].version in bba-cli/Cargo.toml");

    assert_eq!(
        HGY_LATEST, hgy_crate_version,
        "bba_proto::versions::HGY_LATEST must equal open/crates/bba-cli/Cargo.toml version"
    );
    let cmp = compare_semver(HGY_MIN_COMPATIBLE, HGY_LATEST)
        .expect("HGY_MIN_COMPATIBLE and HGY_LATEST must be valid SemVer 2.0");
    assert!(
        matches!(cmp, Ordering::Less | Ordering::Equal),
        "HGY_MIN_COMPATIBLE ({HGY_MIN_COMPATIBLE}) must not exceed HGY_LATEST ({HGY_LATEST})"
    );

    let versions = bba_docgen::machine::versions(&json!({}), "0.1.6");
    assert_eq!(versions["cli"]["latest"], HGY_LATEST);
    assert_eq!(
        versions["cli"]["min_compatible_with_api_v1"],
        HGY_MIN_COMPATIBLE
    );
}
