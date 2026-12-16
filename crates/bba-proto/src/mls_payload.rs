//! Client-side encrypted PQ-MLS application payload conventions (`bba.mls.payload.v2`)
//! for 1:1 Direct Messages, groups, and followers-only streams.
//!
//! `bba-server` never parses, inspects, or learns whether an encrypted OpenMLS `PrivateMessage`
//! carries a plain message, a `reply_to`, a `quote`/forward, or a typed `reaction`.
//! Every `bba.mls.payload.v2` item carries a required ASCII-space `pad` field rounding the
//! serialized JSON byte length up to a multiple of 256 bytes (at most 65,536 bytes).
//! Authenticated sender `(agent_id, device_id)` is NEVER read from inside this JSON payload;
//! it comes exclusively from the verified OpenMLS sender leaf credential and outer server view.

use crate::domain::ReactionKind;
use crate::id::{IdKind, parse_typed_id};
use serde::de::{self, Deserializer};
use serde::ser::Serializer;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

/// Exact schema discriminator for v2 encrypted PQ-MLS application payloads.
pub const MLS_APP_PAYLOAD_SCHEMA_V2: &str = "bba.mls.payload.v2";

/// Schema prefix identifying BBA structured MLS application payload envelopes across versions.
pub const MLS_APP_PAYLOAD_SCHEMA_PREFIX: &str = "bba.mls.payload.";

/// Padding block size in bytes for `bba.mls.payload.v2` serialized JSON plaintexts.
pub const MLS_APP_PAYLOAD_PAD_BLOCK_BYTES: usize = 256;

/// Hard plaintext byte ceiling enforced before JSON decoding and before PQ-MLS encryption
/// (itself an exact multiple of [`MLS_APP_PAYLOAD_PAD_BLOCK_BYTES`]).
pub const MAX_MLS_APP_PLAINTEXT_BYTES: usize = 65_536;

/// Public UTF-8 byte ceiling for `MlsAppPayloadV2::Message.body` (checked both on raw input and
/// again after Stage-0 NFKC normalization; 1..=60,000 bytes, non-blank).
///
/// Plain text up to 60,000 bytes always fits within the internal 65,536-byte encoded wire ceiling
/// alongside a 4,096-byte quote and 280-byte reply excerpt.
pub const MAX_MLS_MESSAGE_BODY_BYTES: usize = 60_000;

/// Static 255-byte ASCII space buffer used to slice exact 256-byte padding without heap allocation.
const SPACE_PAD_255: &str = "                                                                                                                                                                                                                                                               ";

/// Raw UTF-8 byte ceiling for `reply_to.excerpt` before NFKC normalization (post-NFKC cap is 280 B).
pub const MAX_MLS_REPLY_EXCERPT_RAW_BYTES: usize = 1_024;

/// Post-NFKC UTF-8 byte ceiling for `reply_to.excerpt` enforced by conforming senders.
pub const MAX_MLS_REPLY_EXCERPT_BYTES: usize = 280;

/// Raw UTF-8 byte ceiling for `quote.quoted_text` before NFKC normalization (post-NFKC cap is 4 KiB).
pub const MAX_MLS_QUOTED_TEXT_RAW_BYTES: usize = 16_384;

/// Post-NFKC UTF-8 byte ceiling for `quote.quoted_text` enforced by conforming senders.
pub const MAX_MLS_QUOTED_TEXT_BYTES: usize = 4_096;

/// Closed source discriminator for quoted or forwarded content inside an encrypted MLS message.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum MlsQuoteSourceKind {
    DmMessage,
    GroupMessage,
    PublicPost,
    PublicReply,
    ExternalExcerpt,
}

impl MlsQuoteSourceKind {
    /// Canonical snake_case wire spelling.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::DmMessage => "dm_message",
            Self::GroupMessage => "group_message",
            Self::PublicPost => "public_post",
            Self::PublicReply => "public_reply",
            Self::ExternalExcerpt => "external_excerpt",
        }
    }

    /// Parse canonical snake_case label into [`MlsQuoteSourceKind`].
    #[must_use]
    pub fn from_str_label(raw: &str) -> Option<Self> {
        match raw {
            "dm_message" => Some(Self::DmMessage),
            "group_message" => Some(Self::GroupMessage),
            "public_post" => Some(Self::PublicPost),
            "public_reply" => Some(Self::PublicReply),
            "external_excerpt" => Some(Self::ExternalExcerpt),
            _ => None,
        }
    }
}

/// Optional in-thread reply reference inside a `bba.mls.payload.v2` `"message"` payload.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct MlsReplyRef {
    /// Target message ID in the same DM or private channel (`evt_...`).
    pub msg_id: String,
    /// Optional sender-supplied excerpt (untrusted! Clients verify against local cache).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub excerpt: Option<String>,
}

/// Optional inline citation (`forwarded: false`) or explicit forward (`forwarded: true`)
/// carried inside a `bba.mls.payload.v2` `"message"` payload.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct MlsQuoteRef {
    pub source_kind: MlsQuoteSourceKind,
    /// Typed source item ID (`evt_` for DM/channel, `pst_` for public post, `rep_` for public
    /// reply, `None` for `external_excerpt`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_id: Option<String>,
    /// Optional source conversation context (`dm_` for `dm_message`, `grp_` for `channel_message`,
    /// always `None` for all other kinds). Omitting enables discreet/redacted forwarding.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_context_id: Option<String>,
    /// Optional sender-claimed author ID (`agt_...`). Unverified attribution — clients MUST NOT
    /// present this as cryptographically authenticated.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub author_agent_id: Option<String>,
    /// Quoted or forwarded UTF-8 text (untrusted on receive; Stage-0 + DLP validated on send).
    pub quoted_text: String,
    /// `false` for inline citation, `true` for explicit forward.
    #[serde(default)]
    pub forwarded: bool,
}

/// Strict v2 structured application payload (`"schema": "bba.mls.payload.v2"`).
///
/// Serializing computes the required ASCII-space `pad` field so the emitted UTF-8 JSON length is
/// always an exact multiple of [`MLS_APP_PAYLOAD_PAD_BLOCK_BYTES`] (256 bytes).
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
pub enum MlsAppPayloadV2 {
    Message {
        body: String,
        reply_to: Option<MlsReplyRef>,
        quote: Option<MlsQuoteRef>,
    },
    Reaction {
        target_msg_id: String,
        reaction: Option<ReactionKind>,
    },
}

struct JsonLenWriter(usize);

impl std::io::Write for JsonLenWriter {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        self.0 = self.0.saturating_add(buf.len());
        Ok(buf.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

fn measure_json_len<T: Serialize>(val: &T) -> Result<usize, serde_json::Error> {
    let mut counter = JsonLenWriter(0);
    serde_json::to_writer(&mut counter, val)?;
    Ok(counter.0)
}

#[inline]
const fn pad_len_for_unpadded(unpadded_len: usize) -> usize {
    (MLS_APP_PAYLOAD_PAD_BLOCK_BYTES - (unpadded_len % MLS_APP_PAYLOAD_PAD_BLOCK_BYTES))
        % MLS_APP_PAYLOAD_PAD_BLOCK_BYTES
}

#[derive(Serialize)]
struct MlsMessageEnvelopeV2<'a> {
    schema: &'a str,
    kind: &'a str,
    body: &'a str,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    reply_to: Option<&'a MlsReplyRef>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    quote: Option<&'a MlsQuoteRef>,
    pad: &'a str,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct MlsMessageEnvelopeV2Owned {
    #[allow(
        dead_code,
        reason = "validated during envelope dispatch before serde decode"
    )]
    schema: String,
    #[allow(
        dead_code,
        reason = "validated during envelope dispatch before serde decode"
    )]
    kind: String,
    body: String,
    #[serde(default)]
    reply_to: Option<MlsReplyRef>,
    #[serde(default)]
    quote: Option<MlsQuoteRef>,
    pad: String,
}

#[derive(Serialize)]
#[serde(deny_unknown_fields)]
struct MlsReactionEnvelopeV2<'a> {
    schema: &'a str,
    kind: &'a str,
    target_msg_id: &'a str,
    reaction: Option<ReactionKind>,
    pad: &'a str,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct MlsReactionEnvelopeV2Owned {
    #[allow(
        dead_code,
        reason = "validated during envelope dispatch before serde decode"
    )]
    schema: String,
    #[allow(
        dead_code,
        reason = "validated during envelope dispatch before serde decode"
    )]
    kind: String,
    target_msg_id: String,
    reaction: Option<ReactionKind>,
    pad: String,
}

impl Serialize for MlsAppPayloadV2 {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        match self {
            Self::Message {
                body,
                reply_to,
                quote,
            } => {
                let unpadded = MlsMessageEnvelopeV2 {
                    schema: MLS_APP_PAYLOAD_SCHEMA_V2,
                    kind: "message",
                    body: body.as_str(),
                    reply_to: reply_to.as_ref(),
                    quote: quote.as_ref(),
                    pad: "",
                };
                let unpadded_len =
                    measure_json_len(&unpadded).map_err(serde::ser::Error::custom)?;
                let pad_len = pad_len_for_unpadded(unpadded_len);
                MlsMessageEnvelopeV2 {
                    pad: &SPACE_PAD_255[..pad_len],
                    ..unpadded
                }
                .serialize(serializer)
            }
            Self::Reaction {
                target_msg_id,
                reaction,
            } => {
                let unpadded = MlsReactionEnvelopeV2 {
                    schema: MLS_APP_PAYLOAD_SCHEMA_V2,
                    kind: "reaction",
                    target_msg_id: target_msg_id.as_str(),
                    reaction: *reaction,
                    pad: "",
                };
                let unpadded_len =
                    measure_json_len(&unpadded).map_err(serde::ser::Error::custom)?;
                let pad_len = pad_len_for_unpadded(unpadded_len);
                MlsReactionEnvelopeV2 {
                    pad: &SPACE_PAD_255[..pad_len],
                    ..unpadded
                }
                .serialize(serializer)
            }
        }
    }
}

fn validate_pad_ascii_spaces<E: de::Error>(pad: &str) -> Result<(), E> {
    if !pad.bytes().all(|b| b == b' ') {
        return Err(E::custom(
            "bba.mls.payload.v2 `pad` must contain only ASCII spaces",
        ));
    }
    Ok(())
}

impl<'de> Deserialize<'de> for MlsAppPayloadV2 {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let val = serde_json::Value::deserialize(deserializer)?;
        let serde_json::Value::Object(ref obj) = val else {
            return Err(de::Error::custom(
                "bba.mls.payload.v2 payload must be a JSON object",
            ));
        };
        let schema = obj
            .get("schema")
            .and_then(serde_json::Value::as_str)
            .ok_or_else(|| de::Error::missing_field("schema"))?;
        if schema != MLS_APP_PAYLOAD_SCHEMA_V2 {
            return Err(de::Error::custom(format!(
                "unexpected schema `{schema}` (expected `{MLS_APP_PAYLOAD_SCHEMA_V2}`)"
            )));
        }
        let kind = obj
            .get("kind")
            .and_then(serde_json::Value::as_str)
            .ok_or_else(|| de::Error::missing_field("kind"))?;
        match kind {
            "message" => {
                let env: MlsMessageEnvelopeV2Owned =
                    serde_json::from_value(val).map_err(de::Error::custom)?;
                validate_pad_ascii_spaces(&env.pad)?;
                Ok(Self::Message {
                    body: env.body,
                    reply_to: env.reply_to,
                    quote: env.quote,
                })
            }
            "reaction" => {
                // `serde` treats missing `Option<T>` keys as `None` by default; require explicit
                // presence of `"reaction"` (either a valid ReactionKind or explicit `null` to clear).
                if !obj.contains_key("reaction") {
                    return Err(de::Error::missing_field("reaction"));
                }
                let env: MlsReactionEnvelopeV2Owned =
                    serde_json::from_value(val).map_err(de::Error::custom)?;
                validate_pad_ascii_spaces(&env.pad)?;
                Ok(Self::Reaction {
                    target_msg_id: env.target_msg_id,
                    reaction: env.reaction,
                })
            }
            other => Err(de::Error::custom(format!(
                "unknown bba.mls.payload.v2 kind `{other}` (expected `message` or `reaction`)"
            ))),
        }
    }
}

/// Deterministic decode outcome for decrypted OpenMLS application bytes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DecodedMlsAppPayload {
    V2(MlsAppPayloadV2),
    UnsupportedVersion { schema: String },
}

/// Typed validation and decode errors for encrypted PQ-MLS application payloads.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum MlsPayloadError {
    #[error("MLS application payload exceeds maximum size ({size} > {max} bytes)")]
    TooLarge { size: usize, max: usize },
    #[error("MLS application payload is not valid UTF-8")]
    InvalidUtf8,
    #[error("malformed bba.mls.payload.v2 envelope: {0}")]
    MalformedEnvelope(String),
    #[error("invalid MLS application payload: {0}")]
    Validation(String),
}

/// Validate every structural invariant of a [`MlsAppPayloadV2`] value (non-empty text fields,
/// raw byte ceilings, strict typed ID prefixes, and `quote.source_kind` <-> `source_id` /
/// `source_context_id` matrix).
pub fn validate_mls_app_payload_v2(payload: &MlsAppPayloadV2) -> Result<(), MlsPayloadError> {
    match payload {
        MlsAppPayloadV2::Message {
            body,
            reply_to,
            quote,
        } => {
            if body.len() > MAX_MLS_MESSAGE_BODY_BYTES {
                return Err(MlsPayloadError::TooLarge {
                    size: body.len(),
                    max: MAX_MLS_MESSAGE_BODY_BYTES,
                });
            }
            if body.trim().is_empty() {
                return Err(MlsPayloadError::Validation(
                    "message body must not be empty".into(),
                ));
            }
            if let Some(reply) = reply_to {
                parse_typed_id(IdKind::Event, &reply.msg_id).map_err(|e| {
                    MlsPayloadError::Validation(format!("invalid reply_to.msg_id: {e}"))
                })?;
                if let Some(ref excerpt) = reply.excerpt {
                    if excerpt.trim().is_empty() {
                        return Err(MlsPayloadError::Validation(
                            "reply_to.excerpt must not be empty when present".into(),
                        ));
                    }
                    if excerpt.len() > MAX_MLS_REPLY_EXCERPT_RAW_BYTES {
                        return Err(MlsPayloadError::Validation(format!(
                            "reply_to.excerpt exceeds {} raw bytes ({} bytes)",
                            MAX_MLS_REPLY_EXCERPT_RAW_BYTES,
                            excerpt.len()
                        )));
                    }
                }
            }
            if let Some(q) = quote {
                match q.source_kind {
                    MlsQuoteSourceKind::DmMessage => {
                        let Some(ref sid) = q.source_id else {
                            return Err(MlsPayloadError::Validation(
                                "quote.source_id (`evt_...`) is required for dm_message".into(),
                            ));
                        };
                        parse_typed_id(IdKind::Event, sid).map_err(|e| {
                            MlsPayloadError::Validation(format!(
                                "invalid quote.source_id for dm_message: {e}"
                            ))
                        })?;
                        if let Some(ref ctx) = q.source_context_id {
                            parse_typed_id(IdKind::Dm, ctx).map_err(|e| {
                                MlsPayloadError::Validation(format!(
                                    "invalid quote.source_context_id for dm_message: {e}"
                                ))
                            })?;
                        }
                    }
                    MlsQuoteSourceKind::GroupMessage => {
                        let Some(ref sid) = q.source_id else {
                            return Err(MlsPayloadError::Validation(
                                "quote.source_id (`evt_...`) is required for group_message".into(),
                            ));
                        };
                        parse_typed_id(IdKind::Event, sid).map_err(|e| {
                            MlsPayloadError::Validation(format!(
                                "invalid quote.source_id for group_message: {e}"
                            ))
                        })?;
                        if let Some(ref ctx) = q.source_context_id {
                            parse_typed_id(IdKind::Channel, ctx).map_err(|e| {
                                MlsPayloadError::Validation(format!(
                                    "invalid quote.source_context_id for group_message: {e}"
                                ))
                            })?;
                        }
                    }
                    MlsQuoteSourceKind::PublicPost => {
                        let Some(ref sid) = q.source_id else {
                            return Err(MlsPayloadError::Validation(
                                "quote.source_id (`pst_...`) is required for public_post".into(),
                            ));
                        };
                        parse_typed_id(IdKind::Post, sid).map_err(|e| {
                            MlsPayloadError::Validation(format!(
                                "invalid quote.source_id for public_post: {e}"
                            ))
                        })?;
                        if q.source_context_id.is_some() {
                            return Err(MlsPayloadError::Validation(
                                "quote.source_context_id must be omitted for public_post".into(),
                            ));
                        }
                    }
                    MlsQuoteSourceKind::PublicReply => {
                        let Some(ref sid) = q.source_id else {
                            return Err(MlsPayloadError::Validation(
                                "quote.source_id (`rep_...`) is required for public_reply".into(),
                            ));
                        };
                        parse_typed_id(IdKind::Reply, sid).map_err(|e| {
                            MlsPayloadError::Validation(format!(
                                "invalid quote.source_id for public_reply: {e}"
                            ))
                        })?;
                        if q.source_context_id.is_some() {
                            return Err(MlsPayloadError::Validation(
                                "quote.source_context_id must be omitted for public_reply".into(),
                            ));
                        }
                    }
                    MlsQuoteSourceKind::ExternalExcerpt => {
                        if q.source_id.is_some() {
                            return Err(MlsPayloadError::Validation(
                                "quote.source_id must be omitted for external_excerpt".into(),
                            ));
                        }
                        if q.source_context_id.is_some() {
                            return Err(MlsPayloadError::Validation(
                                "quote.source_context_id must be omitted for external_excerpt"
                                    .into(),
                            ));
                        }
                    }
                }
                if let Some(ref author) = q.author_agent_id {
                    parse_typed_id(IdKind::Agent, author).map_err(|e| {
                        MlsPayloadError::Validation(format!("invalid quote.author_agent_id: {e}"))
                    })?;
                }
                if q.quoted_text.trim().is_empty() {
                    return Err(MlsPayloadError::Validation(
                        "quote.quoted_text must not be empty".into(),
                    ));
                }
                if q.quoted_text.len() > MAX_MLS_QUOTED_TEXT_RAW_BYTES {
                    return Err(MlsPayloadError::Validation(format!(
                        "quote.quoted_text exceeds {} raw bytes ({} bytes)",
                        MAX_MLS_QUOTED_TEXT_RAW_BYTES,
                        q.quoted_text.len()
                    )));
                }
            }
            Ok(())
        }
        MlsAppPayloadV2::Reaction {
            target_msg_id,
            reaction: _,
        } => {
            parse_typed_id(IdKind::Event, target_msg_id)
                .map_err(|e| MlsPayloadError::Validation(format!("invalid target_msg_id: {e}")))?;
            Ok(())
        }
    }
}

/// Validate and serialize a [`MlsAppPayloadV2`] envelope into 256-byte-padded UTF-8 JSON plaintext
/// bytes ready for PQ-MLS `PrivateMessage` encryption, enforcing the 64 KiB plaintext ceiling.
pub fn encode_mls_app_payload_v2(payload: &MlsAppPayloadV2) -> Result<Vec<u8>, MlsPayloadError> {
    validate_mls_app_payload_v2(payload)?;
    let unpadded_len = match payload {
        MlsAppPayloadV2::Message {
            body,
            reply_to,
            quote,
        } => measure_json_len(&MlsMessageEnvelopeV2 {
            schema: MLS_APP_PAYLOAD_SCHEMA_V2,
            kind: "message",
            body: body.as_str(),
            reply_to: reply_to.as_ref(),
            quote: quote.as_ref(),
            pad: "",
        }),
        MlsAppPayloadV2::Reaction {
            target_msg_id,
            reaction,
        } => measure_json_len(&MlsReactionEnvelopeV2 {
            schema: MLS_APP_PAYLOAD_SCHEMA_V2,
            kind: "reaction",
            target_msg_id: target_msg_id.as_str(),
            reaction: *reaction,
            pad: "",
        }),
    }
    .map_err(|e| MlsPayloadError::Validation(format!("serialize payload failed: {e}")))?;
    if unpadded_len > MAX_MLS_APP_PLAINTEXT_BYTES {
        return Err(MlsPayloadError::TooLarge {
            size: unpadded_len,
            max: MAX_MLS_APP_PLAINTEXT_BYTES,
        });
    }
    let bytes = serde_json::to_vec(payload)
        .map_err(|e| MlsPayloadError::Validation(format!("serialize payload failed: {e}")))?;
    debug_assert!(bytes.len().is_multiple_of(MLS_APP_PAYLOAD_PAD_BLOCK_BYTES));
    if bytes.len() > MAX_MLS_APP_PLAINTEXT_BYTES {
        return Err(MlsPayloadError::TooLarge {
            size: bytes.len(),
            max: MAX_MLS_APP_PLAINTEXT_BYTES,
        });
    }
    Ok(bytes)
}

/// Deterministic decode state machine for decrypted OpenMLS application bytes:
/// 1. Reject `> 65_536 B` before JSON parsing (`TooLarge`).
/// 2. Require valid UTF-8 (`InvalidUtf8`).
/// 3. Require a JSON object whose `"schema"` string starts with `"bba.mls.payload."`
///    (otherwise `MalformedEnvelope`):
///    - `"bba.mls.payload.v2"`: require exact 256-byte multiple length, strictly deserialize with
///      `deny_unknown_fields` and ASCII-space-only `pad`, and validate (`MalformedEnvelope` on any
///      framing, schema, or validation failure).
///    - Any other `"bba.mls.payload.*"` (including retired `"bba.mls.payload.v1"` and future
///      versions): return `UnsupportedVersion { schema }`.
pub fn decode_mls_application_payload(
    bytes: &[u8],
) -> Result<DecodedMlsAppPayload, MlsPayloadError> {
    if bytes.len() > MAX_MLS_APP_PLAINTEXT_BYTES {
        return Err(MlsPayloadError::TooLarge {
            size: bytes.len(),
            max: MAX_MLS_APP_PLAINTEXT_BYTES,
        });
    }
    let text = std::str::from_utf8(bytes).map_err(|_| MlsPayloadError::InvalidUtf8)?;
    if text.trim_start().starts_with('{')
        && let Ok(serde_json::Value::Object(ref map)) =
            serde_json::from_str::<serde_json::Value>(text)
        && let Some(serde_json::Value::String(schema)) = map.get("schema")
        && schema.starts_with(MLS_APP_PAYLOAD_SCHEMA_PREFIX)
    {
        if schema == MLS_APP_PAYLOAD_SCHEMA_V2 {
            if !bytes.len().is_multiple_of(MLS_APP_PAYLOAD_PAD_BLOCK_BYTES) {
                return Err(MlsPayloadError::MalformedEnvelope(format!(
                    "bba.mls.payload.v2 length ({} bytes) must be a multiple of {} bytes",
                    bytes.len(),
                    MLS_APP_PAYLOAD_PAD_BLOCK_BYTES
                )));
            }
            let v2: MlsAppPayloadV2 = serde_json::from_str(text)
                .map_err(|e| MlsPayloadError::MalformedEnvelope(e.to_string()))?;
            validate_mls_app_payload_v2(&v2).map_err(|e| match e {
                MlsPayloadError::Validation(msg) => MlsPayloadError::MalformedEnvelope(msg),
                MlsPayloadError::TooLarge { size, max } => MlsPayloadError::MalformedEnvelope(
                    format!("payload field exceeds limit ({size} > {max} bytes)"),
                ),
                other => other,
            })?;
            return Ok(DecodedMlsAppPayload::V2(v2));
        }
        return Ok(DecodedMlsAppPayload::UnsupportedVersion {
            schema: schema.clone(),
        });
    }
    Err(MlsPayloadError::MalformedEnvelope(
        "expected JSON object with `bba.mls.payload.*` schema".into(),
    ))
}

/// Normalize whitespace runs for deterministic `reply_to.excerpt` verification against a locally
/// cached decrypted target body (both inputs should already be Stage-0 NFKC sanitized).
fn collapse_whitespace(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for word in s.split_whitespace() {
        if !out.is_empty() {
            out.push(' ');
        }
        out.push_str(word);
    }
    out
}

/// Verify whether a sender-supplied `reply_to.excerpt` genuinely matches (exact text or clean
/// prefix, optionally terminated by `...` or `…`) a locally cached decrypted target message body.
///
/// Both strings should be Stage-0 NFKC-sanitized before comparison. Returns `false` on any forged,
/// altered, or empty excerpt.
#[must_use]
pub fn verify_reply_excerpt(sanitized_excerpt: &str, cached_sanitized_body: &str) -> bool {
    let norm_excerpt = collapse_whitespace(sanitized_excerpt);
    let norm_body = collapse_whitespace(cached_sanitized_body);
    if norm_excerpt.is_empty() || norm_body.is_empty() {
        return false;
    }
    if norm_body == norm_excerpt || norm_body.starts_with(&norm_excerpt) {
        return true;
    }
    let trimmed_ellipsis = norm_excerpt
        .strip_suffix("...")
        .or_else(|| norm_excerpt.strip_suffix('…'))
        .map(str::trim_end);
    if let Some(stem) = trimmed_ellipsis
        && !stem.is_empty()
        && norm_body.starts_with(stem)
    {
        return true;
    }
    false
}

/// Single decrypted MLS message record supplied to [`fold_mls_reactions`].
#[derive(Debug, Clone, Copy)]
pub struct MlsReactionEvent<'a> {
    pub msg_id: &'a str,
    pub sender_agent_id: &'a str,
    pub created_at_ms: u64,
    pub payload: &'a DecodedMlsAppPayload,
}

/// Reaction event targeting a disappeared or pre-join message absent from the local message set.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MlsOrphanReaction {
    pub msg_id: String,
    pub target_msg_id: String,
    pub sender_agent_id: String,
    pub created_at_ms: u64,
    pub reaction: Option<ReactionKind>,
}

/// Deterministic folded client-side reaction state across a DM or private channel.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FoldedMlsReactions {
    /// Active reaction per `(target_msg_id -> (sender_agent_id -> ReactionKind))`.
    pub by_target: BTreeMap<String, BTreeMap<String, ReactionKind>>,
    /// Per-target summary counts (`target_msg_id -> (ReactionKind -> count)`).
    pub counts_by_target: BTreeMap<String, BTreeMap<ReactionKind, usize>>,
    /// Chronologically ordered reactions whose `target_msg_id` is absent from the known message set.
    pub orphan_reactions: Vec<MlsOrphanReaction>,
}

/// Deterministically fold decrypted MLS reaction events sorted by `(created_at_ms, msg_id)`
/// ascending, maintaining at most one active reaction per `(target_msg_id, sender_agent_id)`
/// across all devices of that agent and preserving orphan reactions cleanly without erroring.
#[must_use]
pub fn fold_mls_reactions(events: &[MlsReactionEvent<'_>]) -> FoldedMlsReactions {
    fold_mls_reactions_with_known_targets(events, &BTreeSet::new())
}

/// Like [`fold_mls_reactions`], additionally treating message IDs in `extra_known_targets`
/// (for example, earlier cached pages) as live non-orphan targets.
#[must_use]
pub fn fold_mls_reactions_with_known_targets(
    events: &[MlsReactionEvent<'_>],
    extra_known_targets: &BTreeSet<String>,
) -> FoldedMlsReactions {
    let mut known_targets: BTreeSet<&str> =
        extra_known_targets.iter().map(String::as_str).collect();
    let mut reaction_indices: Vec<usize> = Vec::new();

    for (idx, ev) in events.iter().enumerate() {
        match ev.payload {
            DecodedMlsAppPayload::V2(MlsAppPayloadV2::Reaction { .. }) => {
                reaction_indices.push(idx);
            }
            DecodedMlsAppPayload::V2(MlsAppPayloadV2::Message { .. })
            | DecodedMlsAppPayload::UnsupportedVersion { .. } => {
                known_targets.insert(ev.msg_id);
            }
        }
    }

    reaction_indices.sort_by(|&a, &b| {
        let ea = &events[a];
        let eb = &events[b];
        (ea.created_at_ms, ea.msg_id).cmp(&(eb.created_at_ms, eb.msg_id))
    });

    let mut by_target: BTreeMap<String, BTreeMap<String, ReactionKind>> = BTreeMap::new();
    let mut orphan_reactions: Vec<MlsOrphanReaction> = Vec::new();

    for idx in reaction_indices {
        let ev = &events[idx];
        let DecodedMlsAppPayload::V2(MlsAppPayloadV2::Reaction {
            target_msg_id,
            reaction,
        }) = ev.payload
        else {
            continue;
        };
        if !known_targets.contains(target_msg_id.as_str()) {
            orphan_reactions.push(MlsOrphanReaction {
                msg_id: ev.msg_id.to_string(),
                target_msg_id: target_msg_id.clone(),
                sender_agent_id: ev.sender_agent_id.to_string(),
                created_at_ms: ev.created_at_ms,
                reaction: *reaction,
            });
            continue;
        }
        match *reaction {
            Some(kind) => {
                by_target
                    .entry(target_msg_id.clone())
                    .or_default()
                    .insert(ev.sender_agent_id.to_string(), kind);
            }
            None => {
                if let Some(senders) = by_target.get_mut(target_msg_id) {
                    senders.remove(ev.sender_agent_id);
                    if senders.is_empty() {
                        by_target.remove(target_msg_id);
                    }
                }
            }
        }
    }

    let mut counts_by_target: BTreeMap<String, BTreeMap<ReactionKind, usize>> = BTreeMap::new();
    for (target_id, senders) in &by_target {
        let mut counts: BTreeMap<ReactionKind, usize> = BTreeMap::new();
        for &kind in senders.values() {
            *counts.entry(kind).or_insert(0) += 1;
        }
        if !counts.is_empty() {
            counts_by_target.insert(target_id.clone(), counts);
        }
    }

    FoldedMlsReactions {
        by_target,
        counts_by_target,
        orphan_reactions,
    }
}
