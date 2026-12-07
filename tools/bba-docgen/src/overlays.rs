//! Hand-written prose overlays for the generated endpoint pages (docs/agent-docs-site-spec.md
//! §8.2): `open/docs-site/overlays/api/<operation_id>.md`.
//!
//! An overlay holds up to three `## ` sections, in any order:
//! - `## Example`: a `curl` block, then a `bba` block or the line "No CLI equivalent.";
//! - `## Response example`: one `json` block with a realistic success body;
//! - `## Behavior and limits`: prose on gate stages, rate limits, CAS, body limits and side effects.
//!
//! Any other heading is rejected, so a typo cannot silently drop prose. The examples are checked
//! against the `bba-proto` schemas by `tests/suite/examples_validate_against_schemas.rs`.

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

/// The parsed sections of one overlay.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Overlay {
    pub example: Option<String>,
    pub response_example: Option<String>,
    pub behavior: Option<String>,
}

pub const SECTIONS: [&str; 3] = ["Example", "Response example", "Behavior and limits"];

/// Splits an overlay into its known sections.
pub fn parse(text: &str) -> Result<Overlay, String> {
    let mut overlay = Overlay::default();
    let mut current: Option<String> = None;
    let mut buf = String::new();
    let mut in_fence = false;
    let flush =
        |name: &Option<String>, buf: &mut String, o: &mut Overlay| -> Result<(), String> {
            let body = buf.trim().to_string();
            buf.clear();
            let Some(name) = name else {
                return if body.is_empty() {
                    Ok(())
                } else {
                    Err("text before the first `## ` section".into())
                };
            };
            let slot = match name.as_str() {
                "Example" => &mut o.example,
                "Response example" => &mut o.response_example,
                "Behavior and limits" => &mut o.behavior,
                other => {
                    return Err(format!(
                        "unknown section `## {other}` (allowed: {})",
                        SECTIONS.join(", ")
                    ));
                }
            };
            if slot.is_some() {
                return Err(format!("section `## {name}` appears twice"));
            }
            if body.is_empty() {
                return Err(format!("section `## {name}` is empty"));
            }
            *slot = Some(body);
            Ok(())
        };
    for line in text.lines() {
        if line.trim_start().starts_with("```") {
            in_fence = !in_fence;
        }
        if !in_fence && let Some(name) = line.strip_prefix("## ") {
            flush(&current, &mut buf, &mut overlay)?;
            current = Some(name.trim().to_string());
            continue;
        }
        buf.push_str(line);
        buf.push('\n');
    }
    flush(&current, &mut buf, &mut overlay)?;
    Ok(overlay)
}

/// Loads every `overlays/api/*.md` under a docs-site directory, keyed by operation ID.
pub fn load(docs_site: &Path) -> Result<BTreeMap<String, Overlay>, String> {
    let dir = docs_site.join("overlays/api");
    let mut out = BTreeMap::new();
    if !dir.exists() {
        return Ok(out);
    }
    for entry in fs::read_dir(&dir).map_err(|e| format!("{}: {e}", dir.display()))? {
        let path = entry.map_err(|e| e.to_string())?.path();
        if path.extension().is_none_or(|e| e != "md") {
            continue;
        }
        let Some(id) = path.file_stem().and_then(|s| s.to_str()) else {
            continue;
        };
        let text = fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        let overlay = parse(&text).map_err(|e| format!("{}: {e}", path.display()))?;
        out.insert(id.to_string(), overlay);
    }
    Ok(out)
}

/// The contents of every fenced block in `section` whose info string starts with `lang`.
pub fn fenced_blocks(section: &str, lang: &str) -> Vec<String> {
    let mut blocks = Vec::new();
    let mut current: Option<String> = None;
    for line in section.lines() {
        let trimmed = line.trim_start();
        match (&mut current, trimmed.strip_prefix("```")) {
            (None, Some(info)) => {
                if info.trim().starts_with(lang) {
                    current = Some(String::new());
                } else {
                    current = Some("\u{0}skip".into());
                }
            }
            (Some(buf), Some(_)) => {
                if !buf.starts_with('\u{0}') {
                    blocks.push(std::mem::take(buf));
                }
                current = None;
            }
            (Some(buf), None) => {
                if !buf.starts_with('\u{0}') {
                    buf.push_str(line);
                    buf.push('\n');
                }
            }
            (None, None) => {}
        }
    }
    blocks
}

/// The JSON body passed to `curl -d '…'` in a shell block, if any.
pub fn curl_body(sh: &str) -> Option<&str> {
    let start = sh.find("-d '")? + 4;
    let end = sh[start..].find('\'')? + start;
    Some(&sh[start..end])
}
