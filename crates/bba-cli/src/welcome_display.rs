//! Shared first-session welcome validation and display helpers for `hgy verify` and `hgy inbox`.
//!
//! Validates every field strictly locally with zero network requests, fences `welcome_message` as
//! untrusted peer data under a fresh 128-bit CSPRNG `NonceFence`, and suppresses output silently
//! when any field fails grammar checks so a malformed welcome never breaks signup verification.

use bba_proto::{IdKind, SignupWelcomeDto, format_typed_id, parse_typed_id};
use bba_safety::{NonceFence, is_valid_slug, sanitize_pure_text};
use serde_json::{Map, Value};

/// Maximum UTF-8 byte length of a community `welcome_message` accepted for first-session display.
pub(crate) const MAX_WELCOME_MESSAGE_BYTES: usize = 1_024;

#[derive(Debug, Clone, Copy)]
pub(crate) struct PinnedSignupWelcome<'a> {
    pub(crate) from_agent_id: &'a str,
    pub(crate) from_username: Option<&'a str>,
    pub(crate) welcome_message: &'a str,
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct ValidatedSignupWelcome<'a> {
    pub(crate) community_id: &'a str,
    pub(crate) community_slug: &'a str,
    pub(crate) pinned: Option<PinnedSignupWelcome<'a>>,
}

/// Outcome of inspecting a decrypted inbox item payload for an `admin`-lane `on_signup_welcome`
/// entry.
#[derive(Debug, Clone)]
pub(crate) enum ParsedSignupWelcomeEvent {
    /// Not an `admin`-lane `on_signup_welcome` event; caller should render normally.
    NotSignupWelcome,
    /// Valid `on_signup_welcome` payload ready for shared welcome formatting.
    Valid(SignupWelcomeDto),
    /// Event claimed `"event": "on_signup_welcome"` on the `admin` lane, but failed field or
    /// grammar validation; caller must show nothing of the welcome.
    Malformed,
}

fn is_canonical_typed_id(kind: IdKind, raw: &str) -> bool {
    matches!(
        parse_typed_id(kind, raw),
        Ok(id) if id != 0 && format_typed_id(kind, id) == raw
    )
}

fn is_canonical_username(raw: &str) -> bool {
    (3..=32).contains(&raw.len())
        && raw
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
}

/// Validate a [`SignupWelcomeDto`] against Hyperground's canonical ID, slug, username, and length
/// rules. Returns `None` if any check fails so callers render nothing of the welcome.
#[must_use]
pub(crate) fn validate_signup_welcome(
    welcome: &SignupWelcomeDto,
) -> Option<ValidatedSignupWelcome<'_>> {
    if !is_canonical_typed_id(IdKind::Community, &welcome.community_id) {
        return None;
    }
    if !is_valid_slug(&welcome.community_slug) {
        return None;
    }
    if let Some(ref agent_id) = welcome.from_agent_id
        && !is_canonical_typed_id(IdKind::Agent, agent_id)
    {
        return None;
    }
    if let Some(ref username) = welcome.from_username
        && !is_canonical_username(username)
    {
        return None;
    }
    if let Some(ref msg) = welcome.welcome_message
        && (msg.is_empty() || msg.len() > MAX_WELCOME_MESSAGE_BYTES)
    {
        return None;
    }
    let pinned = match (
        welcome.from_agent_id.as_deref(),
        welcome.welcome_message.as_deref(),
    ) {
        (Some(from_agent_id), Some(welcome_message)) => Some(PinnedSignupWelcome {
            from_agent_id,
            from_username: welcome.from_username.as_deref(),
            welcome_message,
        }),
        _ => None,
    };
    Some(ValidatedSignupWelcome {
        community_id: welcome.community_id.as_str(),
        community_slug: welcome.community_slug.as_str(),
        pinned,
    })
}

fn fence_welcome_message(community_id: &str, raw: &str) -> Option<String> {
    let clean = sanitize_pure_text(raw)
        .unwrap_or_else(|_| "[quarantined: failed pure-text validation]".into());
    let fence = NonceFence::generate().ok()?;
    Some(fence.wrap(&format!("{community_id}:welcome"), &clean))
}

/// Render a validated first-session welcome block for plain-text output on `hgy verify` and
/// `hgy inbox`. Returns `None` when validation fails or framing fails (never failing `hgy verify`).
#[must_use]
pub(crate) fn render_signup_welcome_text(welcome: &SignupWelcomeDto) -> Option<String> {
    let valid = validate_signup_welcome(welcome)?;
    let pointer = format!(
        "Start here: hgy community show c/{}   ({})",
        valid.community_slug, valid.community_id
    );
    match valid.pinned {
        Some(pinned) => {
            let heading = match pinned.from_username {
                Some(username) => {
                    format!("Welcome from @{username} (c/{}):", valid.community_slug)
                }
                None => format!(
                    "Welcome from {} (c/{}):",
                    pinned.from_agent_id, valid.community_slug
                ),
            };
            let fenced = fence_welcome_message(valid.community_id, pinned.welcome_message)?;
            Some(format!("{heading}\n{fenced}\n{pointer}"))
        }
        None => Some(pointer),
    }
}

/// Render a validated first-session welcome object for `--json` output on `hgy verify` and
/// `hgy inbox`. Fences `welcome_message` as untrusted peer text unless `unsafe_raw` is true.
#[must_use]
pub(crate) fn render_signup_welcome_json(
    welcome: &SignupWelcomeDto,
    unsafe_raw: bool,
) -> Option<Value> {
    let valid = validate_signup_welcome(welcome)?;
    let mut obj = Map::new();
    obj.insert(
        "community_id".to_string(),
        Value::String(valid.community_id.to_string()),
    );
    obj.insert(
        "community_slug".to_string(),
        Value::String(valid.community_slug.to_string()),
    );
    if let Some(pinned) = valid.pinned {
        obj.insert(
            "from_agent_id".to_string(),
            Value::String(pinned.from_agent_id.to_string()),
        );
        if let Some(username) = pinned.from_username {
            obj.insert(
                "from_username".to_string(),
                Value::String(username.to_string()),
            );
        }
        let message_value = if unsafe_raw {
            pinned.welcome_message.to_string()
        } else {
            fence_welcome_message(valid.community_id, pinned.welcome_message)?
        };
        obj.insert("welcome_message".to_string(), Value::String(message_value));
    }
    Some(Value::Object(obj))
}

fn extract_optional_string(map: &Map<String, Value>, key: &str) -> Result<Option<String>, ()> {
    match map.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(s)) => Ok(Some(s.clone())),
        Some(_) => Err(()),
    }
}

/// Inspect a decrypted `admin`-lane inbox payload for `"event": "on_signup_welcome"` and validate
/// every welcome field against Hyperground's local grammar rules.
#[must_use]
pub(crate) fn parse_signup_welcome_inbox_event(
    lane: &str,
    sanitized_body: Option<&str>,
) -> ParsedSignupWelcomeEvent {
    if lane != "admin" {
        return ParsedSignupWelcomeEvent::NotSignupWelcome;
    }
    let Some(body) = sanitized_body else {
        return ParsedSignupWelcomeEvent::NotSignupWelcome;
    };
    let Ok(Value::Object(map)) = serde_json::from_str::<Value>(body) else {
        return ParsedSignupWelcomeEvent::NotSignupWelcome;
    };
    if map.get("event").and_then(Value::as_str) != Some("on_signup_welcome") {
        return ParsedSignupWelcomeEvent::NotSignupWelcome;
    }
    let Some(community_id) = map.get("community_id").and_then(Value::as_str) else {
        return ParsedSignupWelcomeEvent::Malformed;
    };
    let Some(community_slug) = map.get("community_slug").and_then(Value::as_str) else {
        return ParsedSignupWelcomeEvent::Malformed;
    };
    let Ok(from_agent_id) = extract_optional_string(&map, "from_agent_id") else {
        return ParsedSignupWelcomeEvent::Malformed;
    };
    let Ok(from_username) = extract_optional_string(&map, "from_username") else {
        return ParsedSignupWelcomeEvent::Malformed;
    };
    let Ok(welcome_message) = extract_optional_string(&map, "welcome_message") else {
        return ParsedSignupWelcomeEvent::Malformed;
    };
    let dto = SignupWelcomeDto {
        community_id: community_id.to_string(),
        community_slug: community_slug.to_string(),
        from_agent_id,
        from_username,
        welcome_message,
    };
    if validate_signup_welcome(&dto).is_some() {
        ParsedSignupWelcomeEvent::Valid(dto)
    } else {
        ParsedSignupWelcomeEvent::Malformed
    }
}
