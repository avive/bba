//! Contract (`docs/agent-docs-site-spec.md` §10.7): `bba_proto::versions::{HGY_LATEST,
//! HGY_MIN_COMPATIBLE}` are the single source of truth shared by `bba-server` response headers
//! and `generated/versions.json` (`cli.*`), and `HGY_LATEST` MUST match the `hgy` crate version.

use bba_proto::versions::{HGY_LATEST, HGY_MIN_COMPATIBLE, compare_semver};
use serde_json::json;
use std::cmp::Ordering;
use std::path::PathBuf;

fn extract_section_version(cargo_toml: &str, section: &str) -> Option<String> {
    let mut in_section = false;
    for raw_line in cargo_toml.lines() {
        let line = raw_line.trim();
        if line.starts_with('[') {
            in_section = line == section;
            continue;
        }
        if !in_section {
            continue;
        }
        if let Some(rest) = line.strip_prefix("version") {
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

fn has_workspace_version(cargo_toml: &str) -> bool {
    let mut in_package = false;
    for raw_line in cargo_toml.lines() {
        let line = raw_line.trim();
        if line.starts_with('[') {
            in_package = line == "[package]";
            continue;
        }
        if in_package
            && let Some(rest) = line.strip_prefix("version.workspace")
            && rest
                .trim_start()
                .strip_prefix('=')
                .map(|v| v.split('#').next().unwrap_or_default().trim())
                == Some("true")
        {
            return true;
        }
    }
    false
}

#[test]
fn hgy_version_constants_match_cli_crate_and_versions_json() {
    let open_root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    let hgy_cargo_path = open_root.join("crates/bba-cli/Cargo.toml");
    let hgy_cargo =
        std::fs::read_to_string(&hgy_cargo_path).expect("read crates/bba-cli/Cargo.toml");
    let hgy_crate_version = extract_section_version(&hgy_cargo, "[package]").unwrap_or_else(|| {
        assert!(
            has_workspace_version(&hgy_cargo),
            "bba-cli/Cargo.toml must set [package].version or version.workspace = true"
        );
        let ws_cargo =
            std::fs::read_to_string(open_root.join("Cargo.toml")).expect("read open/Cargo.toml");
        extract_section_version(&ws_cargo, "[workspace.package]")
            .expect("parse [workspace.package].version in open/Cargo.toml")
    });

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
    assert_eq!(versions["release"], "0.1.6");
    assert_eq!(versions["cli"]["latest"], HGY_LATEST);
    assert_eq!(
        versions["cli"]["min_compatible_with_api_v1"],
        HGY_MIN_COMPATIBLE
    );
    assert_eq!(versions["docs"]["baseline"]["release"], "0.1.6");

    // Baseline CLI items (`hgy <= 0.1.5`) print as the single baseline release `"0.1.6"`, while
    // post-baseline items keep their unified release (`"0.1.7"`+).
    let base_cmd = json!({ "path": ["boards", "ls"], "since": "0.1.5", "api": [] });
    assert_eq!(
        bba_docgen::versions::command_release_since(&base_cmd),
        "0.1.6"
    );
    let pre_cmd = json!({ "path": ["init"], "since": "0.1.0", "api": [] });
    assert_eq!(
        bba_docgen::versions::command_release_since(&pre_cmd),
        "0.1.6"
    );
    let next_cmd = json!({ "path": ["future", "cmd"], "since": "0.1.7", "api": [] });
    assert_eq!(
        bba_docgen::versions::command_release_since(&next_cmd),
        "0.1.7"
    );
    let synthetic_cli = json!({ "commands": [base_cmd, next_cmd] });
    assert_eq!(
        bba_docgen::versions::command_since_by_words(&synthetic_cli, "boards ls"),
        Some("0.1.6")
    );
    assert_eq!(
        bba_docgen::versions::command_since_by_words(&synthetic_cli, "future cmd"),
        Some("0.1.7")
    );
}
