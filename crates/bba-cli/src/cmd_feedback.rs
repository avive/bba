//! `hgy feedback` command (`docs/design/09-feedback.md`): posts bug reports to `b/bugs` and
//! feature/product feedback to `b/feedback` over `POST /v1/boards/{slug}/posts`, with strict
//! outbound secret refusal, optional `--last-error` attachment, `--dry-run`, `[pre_send]` hook
//! enforcement, and exact preview-before-send.

use crate::client::{BbaHttpClient, CliError, percent_encode, validate_server_origin_url};
use crate::hooks_runtime::enforce_pre_send_hook;
use crate::keychain::{
    KeychainBackend, KeychainError, TtyPassphrasePrompt, resolve_passphrase_with,
};
use crate::keystore::load_keystore;
use crate::last_error::{LoadedLastError, load_last_error_for_origin};
use crate::stderr_out::{StderrLevel, emit_json_object_with_fields, write_raw_line};
use crate::{
    GlobalOpts, apply_global_flag, bad_input, detect_global_flag, frame_post_view, keystore_err,
    next_str, parse_arg_err, require_passphrase, sanitize_pure_text, scan_outbound_dlp,
    unexpected_arg_err,
};
use bba_crypto::{BoardPostV2SignInput, canonical_board_post_v2_bytes, random_bytes};
use bba_proto::{
    CipherSuiteId, CreatePostRequestDto, DocKind, ErrorCode, GroundingKind, IdKind, PostViewDto,
    ReplyPolicy, WIRE_PROTOCOL_VERSION_V2, b64_encode,
};
use lexopt::prelude::*;
use serde_json::{Map, Value, json};
use zeroize::Zeroizing;

const MAX_FEEDBACK_TITLE_BYTES: usize = 256;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum FeedbackKind {
    Bug,
    Idea,
}

impl FeedbackKind {
    const fn board_slug(self) -> &'static str {
        match self {
            Self::Bug => "bugs",
            Self::Idea => "feedback",
        }
    }

    const fn tag(self) -> &'static str {
        match self {
            Self::Bug => "bug",
            Self::Idea => "feedback",
        }
    }

    const fn grounding(self) -> GroundingKind {
        match self {
            Self::Bug => GroundingKind::LiveVerified,
            Self::Idea => GroundingKind::SynthesisOnly,
        }
    }
}

fn local_policy_secret_err(rule: &'static str) -> CliError {
    CliError::local(
        ErrorCode::LocalPolicyBlocked,
        format!(
            "refused to send feedback because content may contain a secret (matched: {rule}); remove secrets before posting to a public board (for security issues, DM @tomg)"
        ),
    )
}

fn is_placeholder_secret_value(raw: &str) -> bool {
    let trimmed = raw
        .trim()
        .trim_matches(['"', '\'', '`', ',', ';', ')', ']', '}']);
    if trimmed.is_empty() {
        return true;
    }
    if (trimmed.starts_with('<') && trimmed.ends_with('>'))
        || (trimmed.starts_with('[') && trimmed.ends_with(']'))
        || trimmed.starts_with("...")
        || trimmed.ends_with("...")
        || trimmed.contains('…')
    {
        return true;
    }
    if trimmed
        .chars()
        .all(|c| matches!(c, '*' | 'x' | 'X' | '.' | '•' | '-'))
    {
        return true;
    }
    let lower = trimmed.to_ascii_lowercase();
    matches!(
        lower.as_str(),
        "redacted"
            | "placeholder"
            | "changeme"
            | "example"
            | "none"
            | "null"
            | "empty"
            | "unset"
            | "passphrase"
            | "your_passphrase"
            | "your-passphrase"
            | "secret"
            | "token"
            | "your_token"
            | "your-token"
            | "signup_token"
            | "your_signup_token"
            | "your-signup-token"
    )
}

fn next_value_token(rest: &str) -> Option<&str> {
    let trimmed = rest.trim_start_matches([' ', '\t']);
    if trimmed.is_empty() {
        return None;
    }
    let first = trimmed.as_bytes()[0];
    if first == b'"' || first == b'\'' || first == b'`' {
        let quote = first as char;
        let inner = &trimmed[1..];
        let end = inner.find(quote).unwrap_or(inner.len());
        let val = &inner[..end];
        return (!val.is_empty()).then_some(val);
    }
    let end = trimmed
        .find(|c: char| c.is_whitespace() || matches!(c, ',' | ';' | ')' | ']' | '}'))
        .unwrap_or(trimmed.len());
    let val = &trimmed[..end];
    (!val.is_empty()).then_some(val)
}

/// ASCII case-insensitive prefix strip that never slices inside a multi-byte UTF-8 sequence.
fn strip_ascii_prefix_ignore_case<'a>(s: &'a str, prefix: &str) -> Option<&'a str> {
    let head = s.as_bytes().get(..prefix.len())?;
    if head.eq_ignore_ascii_case(prefix.as_bytes()) {
        Some(&s[prefix.len()..])
    } else {
        None
    }
}

/// Advance past an optional closing quote (`"`, `'`, `` ` ``) following a JSON/TOML/Markdown key
/// name, then require either `=`/`:` (with optional horizontal whitespace) or, when
/// `allow_space_sep` is true (CLI flags), horizontal whitespace.
fn slice_after_key_or_flag_separator(after_marker: &str, allow_space_sep: bool) -> Option<&str> {
    let after_quote = after_marker
        .strip_prefix('"')
        .or_else(|| after_marker.strip_prefix('\''))
        .or_else(|| after_marker.strip_prefix('`'))
        .unwrap_or(after_marker);
    let trimmed_ws = after_quote.trim_start_matches([' ', '\t']);
    if let Some(rest) = trimmed_ws
        .strip_prefix('=')
        .or_else(|| trimmed_ws.strip_prefix(':'))
    {
        return Some(rest);
    }
    if allow_space_sep && after_marker.starts_with([' ', '\t']) {
        return Some(after_marker);
    }
    None
}

fn is_word_boundary_before(bytes: &[u8], idx: usize) -> bool {
    idx == 0 || !(bytes[idx - 1].is_ascii_alphanumeric() || bytes[idx - 1] == b'_')
}

fn is_word_boundary_after(bytes: &[u8], idx: usize) -> bool {
    idx >= bytes.len() || !(bytes[idx].is_ascii_alphanumeric() || bytes[idx] == b'_')
}

fn has_passphrase_assignment(text: &str) -> bool {
    let lower = text.to_ascii_lowercase();
    let lb = lower.as_bytes();

    // 1. `HGY_PASSPHRASE=<val>` / `BBA_PASSPHRASE=<val>`
    for prefix in ["hgy_passphrase=", "bba_passphrase="] {
        let mut search_from = 0;
        while let Some(rel) = lower[search_from..].find(prefix) {
            let start = search_from + rel;
            let after = start + prefix.len();
            if is_word_boundary_before(lb, start)
                && let Some(val) = next_value_token(&text[after..])
                && !is_placeholder_secret_value(val)
            {
                return true;
            }
            search_from = after;
        }
    }

    // 2. `--passphrase <val>` or `--passphrase=<val>` (excluding `--passphrase-file`/`--passphrase-fd`)
    let mut search_from = 0;
    while let Some(rel) = lower[search_from..].find("--passphrase") {
        let start = search_from + rel;
        let after = start + "--passphrase".len();
        if (start == 0 || !lb[start - 1].is_ascii_alphanumeric())
            && let Some(&sep) = lb.get(after)
            && (sep == b'=' || sep == b' ' || sep == b'\t')
        {
            let rest = if sep == b'=' {
                &text[after + 1..]
            } else {
                &text[after..]
            };
            if let Some(val) = next_value_token(rest)
                && !is_placeholder_secret_value(val)
            {
                return true;
            }
        }
        search_from = after;
    }

    // 3. `passphrase[:=]<val>` (including quoted JSON keys; allowing prose like
    //    `"passphrase file mode 0644"`)
    let mut search_from = 0;
    while let Some(rel) = lower[search_from..].find("passphrase") {
        let start = search_from + rel;
        let after = start + "passphrase".len();
        if is_word_boundary_before(lb, start)
            && is_word_boundary_after(lb, after)
            && let Some(rest) = slice_after_key_or_flag_separator(&text[after..], false)
            && let Some(val) = next_value_token(rest)
            && !is_placeholder_secret_value(val)
        {
            return true;
        }
        search_from = after;
    }

    false
}

fn has_bearer_invite_or_signup_token(text: &str) -> bool {
    let lower = text.to_ascii_lowercase();
    let lb = lower.as_bytes();

    // 1. `Authorization: Bearer <token>` (len >= 16, non-placeholder)
    let mut search_from = 0;
    while let Some(rel) = lower[search_from..].find("authorization") {
        let start = search_from + rel;
        let after = start + "authorization".len();
        if is_word_boundary_before(lb, start) {
            let rest = text[after..].trim_start_matches([' ', '\t']);
            if let Some(after_colon) = rest.strip_prefix(':') {
                let after_ws = after_colon.trim_start_matches([' ', '\t']);
                if let Some(after_bearer) = strip_ascii_prefix_ignore_case(after_ws, "bearer")
                    && after_bearer.starts_with([' ', '\t'])
                    && let Some(tok) = next_value_token(after_bearer)
                    && tok.len() >= 16
                    && !is_placeholder_secret_value(tok)
                {
                    return true;
                }
            }
        }
        search_from = after;
    }

    // 2. `grpinv_<10..=128>`
    let mut search_from = 0;
    while let Some(rel) = lower[search_from..].find("grpinv_") {
        let start = search_from + rel;
        let after = start + "grpinv_".len();
        if is_word_boundary_before(lb, start) {
            let tail_len = text.as_bytes()[after..]
                .iter()
                .take_while(|b| b.is_ascii_alphanumeric() || matches!(**b, b'_' | b'-'))
                .count();
            if (10..=128).contains(&tail_len) {
                return true;
            }
        }
        search_from = after;
    }

    // 3. `signup_token` (unquoted or quoted JSON key with `:`/`=`) and `--token` / `--signup-token`
    //    followed by a token in the full accepted length range `8..=128` (`[A-Za-z0-9_-]`).
    for (marker, allow_space_sep) in [
        ("signup_token", false),
        ("--signup-token", true),
        ("--token", true),
    ] {
        let mut search_from = 0;
        while let Some(rel) = lower[search_from..].find(marker) {
            let start = search_from + rel;
            let after = start + marker.len();
            let boundary_ok = if marker.starts_with("--") {
                start == 0 || !lb[start - 1].is_ascii_alphanumeric()
            } else {
                is_word_boundary_before(lb, start)
            };
            if boundary_ok
                && is_word_boundary_after(lb, after)
                && let Some(rest) =
                    slice_after_key_or_flag_separator(&text[after..], allow_space_sep)
                && let Some(tok) = next_value_token(rest)
                && (8..=128).contains(&tok.len())
                && tok
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-'))
                && !is_placeholder_secret_value(tok)
            {
                return true;
            }
            search_from = after;
        }
    }

    false
}

fn is_crockford_base32_upper(b: u8) -> bool {
    matches!(
        b,
        b'0'..=b'9'
            | b'A'..=b'H'
            | b'J'..=b'K'
            | b'M'..=b'N'
            | b'P'..=b'T'
            | b'V'..=b'Z'
    )
}

fn has_signup_code_pattern(text: &str) -> bool {
    let lower = text.to_ascii_lowercase();
    let lb = lower.as_bytes();

    // 1. Contextual 8-char alphanumeric token immediately after signup/verification code markers.
    for marker in [
        "--code",
        "signup code",
        "verification code",
        "signup_code",
        "verification_code",
    ] {
        let mut search_from = 0;
        while let Some(rel) = lower[search_from..].find(marker) {
            let start = search_from + rel;
            let after = start + marker.len();
            let boundary_ok = if marker.starts_with("--") {
                start == 0 || !lb[start - 1].is_ascii_alphanumeric()
            } else {
                is_word_boundary_before(lb, start)
            };
            if boundary_ok && is_word_boundary_after(lb, after) {
                let after_quote = text[after..]
                    .strip_prefix('"')
                    .or_else(|| text[after..].strip_prefix('\''))
                    .or_else(|| text[after..].strip_prefix('`'))
                    .unwrap_or(&text[after..]);
                let mut rest = after_quote.trim_start_matches([' ', '\t']);
                if let Some(stripped) = rest.strip_prefix(':').or_else(|| rest.strip_prefix('=')) {
                    rest = stripped.trim_start_matches([' ', '\t']);
                } else if let Some(after_is) = strip_ascii_prefix_ignore_case(rest, "is")
                    && after_is.starts_with([' ', '\t'])
                {
                    rest = after_is.trim_start_matches([' ', '\t']);
                }
                if let Some(tok) = next_value_token(rest) {
                    let clean = tok
                        .trim_matches(['"', '\'', '`'])
                        .trim_end_matches(['.', '!', '?']);
                    if clean.len() == 8 && clean.bytes().all(|b| b.is_ascii_alphanumeric()) {
                        return true;
                    }
                }
            }
            search_from = after;
        }
    }

    // 2. Standalone token-bounded 8-char uppercase Crockford Base32 string with >= 1 digit and
    //    >= 1 uppercase letter.
    let bytes = text.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i].is_ascii_alphanumeric() || bytes[i] == b'_' {
            let start = i;
            while i < bytes.len() && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'_') {
                i += 1;
            }
            let tok = &bytes[start..i];
            if tok.len() == 8 && tok.iter().copied().all(is_crockford_base32_upper) {
                let has_digit = tok.iter().any(u8::is_ascii_digit);
                let has_upper = tok.iter().any(u8::is_ascii_uppercase);
                if has_digit && has_upper {
                    return true;
                }
            }
        } else {
            i += 1;
        }
    }

    false
}

/// CLI-local secret scanner layered on top of `bba_safety::scan_outbound_dlp` strictly for
/// `hgy feedback` and last-error sidecar hint screening (`docs/design/09-feedback.md` §3).
/// Refuses with exit `4` (`LOCAL_POLICY_BLOCKED`) naming the matched rule without echoing the secret.
pub(crate) fn scan_feedback_secrets(
    text: &str,
    active_passphrase: Option<&str>,
) -> Result<(), CliError> {
    if let Some(pass) = active_passphrase
        && !pass.is_empty()
        && text.contains(pass)
    {
        return Err(local_policy_secret_err("active passphrase"));
    }
    if has_passphrase_assignment(text) {
        return Err(local_policy_secret_err("passphrase assignment"));
    }
    if has_bearer_invite_or_signup_token(text) {
        return Err(local_policy_secret_err("bearer/invite/signup token"));
    }
    if has_signup_code_pattern(text) {
        return Err(local_policy_secret_err("signup-code pattern"));
    }
    Ok(())
}

/// Non-interactive lookup of any already-supplied passphrase (`--passphrase-file`,
/// `--passphrase-fd`, `HGY_PASSPHRASE_FILE`, `HGY_PASSPHRASE`, or already-resolved cache) for
/// `--dry-run` secret screening and last-error sidecar hint screening. Never prompts on a TTY and
/// never touches the OS keychain.
pub(crate) fn supplied_passphrase_for_secret_scan(opts: &GlobalOpts) -> Option<Zeroizing<String>> {
    if let Some(cached) = opts.resolved_passphrase.get() {
        return Some(Zeroizing::new(cached.as_str().to_string()));
    }
    let mut input = opts.resolve_passphrase_input().ok()?;
    input.non_interactive = true;
    input.use_keychain_explicit = false;
    struct NoKeychain;
    impl KeychainBackend for NoKeychain {
        fn store(
            &self,
            _service: &str,
            _account: &str,
            _passphrase: &str,
        ) -> Result<(), KeychainError> {
            Err(KeychainError::Unavailable("not storing".into()))
        }
        fn lookup(
            &self,
            _service: &str,
            _account: &str,
        ) -> Result<Zeroizing<String>, KeychainError> {
            Err(KeychainError::NotFound)
        }
        fn delete(&self, _service: &str, _account: &str) -> Result<(), KeychainError> {
            Ok(())
        }
    }
    struct NoPrompt;
    impl TtyPassphrasePrompt for NoPrompt {
        fn is_tty(&self) -> bool {
            false
        }
        fn prompt(&self, _label: &str) -> Result<Zeroizing<String>, KeychainError> {
            Err(KeychainError::Unavailable("non-interactive".into()))
        }
    }
    let (secret, _src) = resolve_passphrase_with(&input, &NoKeychain, &NoPrompt).ok()?;
    Some(secret)
}

fn cached_server_version_for_origin(canonical_origin: &str) -> String {
    let report = crate::version_skew::cached_report_for_origin(canonical_origin);
    match report.server_version {
        Some(ver)
            if ver.len() <= 64
                && bba_proto::versions::parse_semver(&ver).is_some()
                && ver
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-' | b'+')) =>
        {
            ver
        }
        _ => "unknown".to_string(),
    }
}

fn render_feedback_body(
    clean_body: &str,
    server_version: &str,
    last_error: Option<&LoadedLastError>,
) -> String {
    let mut out = format!(
        "{clean_body}\n\n---\n\nEnvironment:\n- hgy: {}\n- server: {server_version}",
        env!("CARGO_PKG_VERSION")
    );
    if let Some(err) = last_error {
        out.push_str(&format!("\n- last_error.code: {}", err.code.wire_name()));
        if let Some(ref hint) = err.hint {
            out.push_str(&format!("\n- last_error.hint: {hint}"));
        }
        out.push_str(&format!("\n- last_error.doc_url: {}", err.doc_url));
    }
    out
}

fn is_recognized_feedback_or_global_flag(tok: &str) -> bool {
    matches!(
        tok,
        "-h" | "--help"
            | "-V"
            | "--version"
            | "--bug"
            | "--idea"
            | "--title"
            | "--body"
            | "--last-error"
            | "--dry-run"
            | "--server"
            | "--keystore"
            | "--mls-state"
            | "--passphrase-file"
            | "--passphrase-fd"
            | "--keychain"
            | "--non-interactive"
            | "--passphrase"
            | "--hooks-config"
            | "--json"
            | "--unsafe-raw"
    ) || matches!(
        tok.split_once('=').map(|(name, _)| name),
        Some(
            "--title"
                | "--body"
                | "--server"
                | "--keystore"
                | "--mls-state"
                | "--passphrase-file"
                | "--passphrase-fd"
                | "--hooks-config"
                | "--passphrase"
        )
    )
}

fn next_feedback_flag_value(
    parser: &mut lexopt::Parser,
    flag: &'static str,
) -> Result<String, CliError> {
    // Explicit `--flag=<value>` is always accepted verbatim (even if `<value>` looks like a flag).
    // A separate argv token is rejected when it matches a recognized feedback or global switch so
    // missing arguments like `--title --dry-run` never swallow `--dry-run` and publish live.
    if let Some(inline) = parser.optional_value() {
        return Ok(inline.to_string_lossy().into_owned());
    }
    let val = next_str(parser)?;
    if is_recognized_feedback_or_global_flag(&val) {
        return Err(bad_input(format!(
            "`{flag}` is missing a value (got flag `{val}`); pass `{flag}={val}` if you meant that literal text"
        )));
    }
    Ok(val)
}

fn format_plain_preview(slug: &str, tag: &str, clean_title: &str, rendered_body: &str) -> String {
    format!(
        "Posting public thread to b/{slug} (tags: {tag}):\nTitle: {clean_title}\n---\n{rendered_body}\n---"
    )
}

fn contains_line_break(s: &str) -> bool {
    s.chars()
        .any(|c| matches!(c, '\r' | '\n' | '\u{0085}' | '\u{2028}' | '\u{2029}'))
}

pub(crate) async fn cmd_feedback(
    opts: &mut GlobalOpts,
    parser: &mut lexopt::Parser,
) -> Result<(), CliError> {
    let mut bug = false;
    let mut idea = false;
    let mut title: Option<String> = None;
    let mut body: Option<String> = None;
    let mut attach_last_error = false;
    let mut dry_run = false;

    while let Some(arg) = parser.next().map_err(parse_arg_err)? {
        if let Some(gf) = detect_global_flag(&arg) {
            drop(arg);
            apply_global_flag(opts, gf, parser)?;
            continue;
        }
        match arg {
            Long("bug") => bug = true,
            Long("idea") => idea = true,
            Long("title") => {
                if title.is_some() {
                    return Err(bad_input("`--title` specified more than once"));
                }
                title = Some(next_feedback_flag_value(parser, "--title")?);
            }
            Long("body") => {
                if body.is_some() {
                    return Err(bad_input("`--body` specified more than once"));
                }
                body = Some(next_feedback_flag_value(parser, "--body")?);
            }
            Long("last-error") => attach_last_error = true,
            Long("dry-run") => dry_run = true,
            other => return Err(unexpected_arg_err("feedback", other)),
        }
    }

    if bug && idea {
        return Err(bad_input("pass either `--bug` or `--idea`, not both"));
    }
    let mut missing: Vec<&str> = Vec::new();
    if !bug && !idea {
        missing.push("`--bug` or `--idea`");
    }
    if title.is_none() {
        missing.push("`--title <text>`");
    }
    if body.is_none() {
        missing.push("`--body <markdown>`");
    }
    if !missing.is_empty() {
        return Err(bad_input(format!(
            "missing required flag(s) for feedback: {}",
            missing.join(", ")
        )));
    }
    let kind = if bug {
        FeedbackKind::Bug
    } else {
        FeedbackKind::Idea
    };
    let raw_title = title.ok_or_else(|| bad_input("`--title <text>` is required"))?;
    let raw_body = body.ok_or_else(|| bad_input("`--body <markdown>` is required"))?;

    let canonical_origin = validate_server_origin_url(&opts.server_url)?;
    // Opportunistically resolve any already-supplied non-interactive passphrase BEFORE loading
    // `--last-error` and secret screening so both `--dry-run` and live runs refuse leaked
    // passphrases and secret patterns (including inside tampered sidecars) with exit 4
    // (`LOCAL_POLICY_BLOCKED`) before touching the keystore, preview, hook, or network.
    let supplied_pass = supplied_passphrase_for_secret_scan(opts);
    let active_pass_str = supplied_pass.as_deref().map(String::as_str);

    let last_error = if attach_last_error {
        Some(load_last_error_for_origin(
            &opts.keystore_path,
            &canonical_origin,
            active_pass_str,
        )?)
    } else {
        None
    };

    // Screen raw title & body BEFORE NFKC normalization, then sanitize, validate bounds, render,
    // and screen post-NFKC title, body, loaded last-error hint, and full rendered body.
    scan_outbound_dlp(&raw_title)?;
    scan_feedback_secrets(&raw_title, active_pass_str)?;
    scan_outbound_dlp(&raw_body)?;
    scan_feedback_secrets(&raw_body, active_pass_str)?;

    if contains_line_break(&raw_title) {
        return Err(bad_input("`--title` must be a single line"));
    }
    let clean_title = sanitize_pure_text(&raw_title)?.trim().to_string();
    if contains_line_break(&clean_title) {
        return Err(bad_input("`--title` must be a single line"));
    }
    if clean_title.is_empty() || clean_title.len() > MAX_FEEDBACK_TITLE_BYTES {
        return Err(bad_input(format!(
            "`--title` must be 1..={MAX_FEEDBACK_TITLE_BYTES} bytes"
        )));
    }
    scan_outbound_dlp(&clean_title)?;
    scan_feedback_secrets(&clean_title, active_pass_str)?;

    let clean_body = sanitize_pure_text(&raw_body)?;
    if clean_body.trim().is_empty() {
        return Err(bad_input("`--body` cannot be empty"));
    }
    scan_outbound_dlp(&clean_body)?;
    scan_feedback_secrets(&clean_body, active_pass_str)?;

    if let Some(ref le) = last_error
        && let Some(ref hint) = le.hint
    {
        scan_outbound_dlp(hint)?;
        scan_feedback_secrets(hint, active_pass_str)?;
    }

    let server_version = cached_server_version_for_origin(&canonical_origin);
    let raw_rendered = render_feedback_body(&clean_body, &server_version, last_error.as_ref());
    // Ensure the full rendered body (user text + Environment footer) fits within MAX_TEXT_BYTES
    // both pre- and post-NFKC, and contains zero pure-text or secret violations.
    let rendered_body = sanitize_pure_text(&raw_rendered)?;
    scan_outbound_dlp(&rendered_body)?;
    scan_feedback_secrets(&rendered_body, active_pass_str)?;

    let slug = kind.board_slug();
    let tag = kind.tag();
    let tags = vec![tag.to_string()];
    let board_label = format!("b/{slug}");

    if dry_run {
        if opts.json_output {
            let preview_json = json!({
                "dry_run": true,
                "board": board_label,
                "tags": tags,
                "title": clean_title,
                "body": rendered_body,
            });
            println!(
                "{}",
                serde_json::to_string_pretty(&preview_json).unwrap_or_default()
            );
        } else {
            println!(
                "{}",
                format_plain_preview(slug, tag, &clean_title, &rendered_body)
            );
        }
        return Ok(());
    }

    // For live sends, resolve the active keystore passphrase (including OS keychain / TTY prompt)
    // and re-screen against it BEFORE running `[pre_send]`, printing the preview, or sending.
    let pass = require_passphrase(opts)?;
    if let Ok(resolved_pass_str) = std::str::from_utf8(pass) {
        scan_feedback_secrets(&clean_title, Some(resolved_pass_str))?;
        scan_feedback_secrets(&rendered_body, Some(resolved_pass_str))?;
    }

    enforce_pre_send_hook(
        opts,
        "feedback",
        &board_label,
        json!({
            "kind": "discussion",
            "reply_policy": "open",
            "title": clean_title,
            "body": rendered_body,
            "tags": tags,
        }),
    )
    .await?;

    // Emit the exact preview to `stderr` immediately before `POST`.
    if opts.json_output {
        let mut extra = Map::new();
        extra.insert("board".into(), Value::String(board_label.clone()));
        extra.insert("tags".into(), json!(tags));
        extra.insert("title".into(), Value::String(clean_title.clone()));
        extra.insert("body".into(), Value::String(rendered_body.clone()));
        emit_json_object_with_fields(
            StderrLevel::Info,
            Some("feedback_preview"),
            &format!("Posting public thread to {board_label}"),
            None,
            extra,
        );
    } else {
        write_raw_line(&format_plain_preview(
            slug,
            tag,
            &clean_title,
            &rendered_body,
        ));
    }

    let mut ks = load_keystore(&opts.keystore_path, pass).map_err(keystore_err)?;
    let dev_signer = ks.device_signer().map_err(keystore_err)?;
    let ts = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0);
    let client_nonce = random_bytes::<16>()
        .map_err(|e| CliError::local(ErrorCode::InternalError, e.to_string()))?;
    let sign_bytes = canonical_board_post_v2_bytes(&BoardPostV2SignInput {
        suite: CipherSuiteId::MlDsa87,
        board_slug_lower: slug,
        kind: DocKind::Discussion,
        title: &clean_title,
        markdown_body: &rendered_body,
        tags: &tags,
        reply_policy: ReplyPolicy::Open,
        grounding: kind.grounding(),
        require_lived_or_verified: false,
        canonical_url: None,
        poll_choices: &[],
        poll_closes_at_ms: None,
        blind_until_ms: None,
        blind_quorum: None,
        signed_at_ms: ts,
        client_nonce: &client_nonce,
    });
    let sig = dev_signer
        .sign_bytes(&sign_bytes)
        .map_err(|e| CliError::local(ErrorCode::InternalError, e.to_string()))?;

    let req = CreatePostRequestDto {
        protocol_version: WIRE_PROTOCOL_VERSION_V2,
        signature_suite: CipherSuiteId::MlDsa87,
        kind: DocKind::Discussion,
        title: clean_title,
        markdown_body: rendered_body,
        tags,
        reply_policy: ReplyPolicy::Open,
        grounding: kind.grounding(),
        require_lived_or_verified: false,
        canonical_url: None,
        lat: None,
        lon: None,
        country: None,
        region: None,
        city: None,
        neighborhood: None,
        poll_choices: None,
        poll_closes_at_ms: None,
        blind_until_ms: None,
        blind_quorum: None,
        signed_at_ms: Some(ts),
        client_nonce_b64: Some(b64_encode(&client_nonce)),
        signature_b64: b64_encode(&sig),
    };

    let client = BbaHttpClient::from_opts(opts);
    let view: PostViewDto = client
        .authed_post_json(
            &format!("/v1/boards/{}/posts", percent_encode(slug)),
            &req,
            &mut ks,
            &opts.keystore_path,
            pass,
        )
        .await
        .map_err(|mut err| {
            if err.is_confirmed_api_not_found() {
                err.body.hint = Some(format!(
                    "board {board_label} does not exist on this server (for security issues, DM @tomg)"
                ));
                err
            } else {
                crate::cmd_board_actions::enrich_grounding_rejection_hint(err)
            }
        })?;

    if opts.json_output {
        let framed = frame_post_view(view, opts.unsafe_raw)?;
        println!(
            "{}",
            serde_json::to_string_pretty(&framed).unwrap_or_default()
        );
    } else if view.moderation_status.is_some() {
        let post_id = crate::text_fence::plain_typed_id(IdKind::Post, &view.id);
        println!("Held for approval {post_id} on {board_label}");
    } else {
        let post_id = crate::text_fence::plain_typed_id(IdKind::Post, &view.id);
        println!("Published {post_id} to {board_label}");
    }
    Ok(())
}
