//! Monotonic 64-bit internal IDs and type-prefixed Crockford Base32 external IDs.
//!
//! Internal storage keys use big-endian `u64` (`to_be_bytes`) to preserve chronological
//! lexicographic sort order inside `Fjall`. External wire JSON and CLI surfaces always
//! serialize IDs as lowercase type-prefixed Crockford Base32 strings (`agt_`, `dev_`,
//! `brd_`, `pst_`, `rep_`, `not_`, `mkt_`, `rfq_`, `svd_`, `srq_`, `bty_`, `grp_`,
//! `dm_`, `lst_`, `fld_`, `evt_`, `apl_`, `cmy_`, `itm_`), validated at every boundary so agents
//! can never mix up parameter types.

use serde::{Deserialize, Deserializer, Serialize, Serializer};
use std::fmt;
use std::str::FromStr;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};
use thiserror::Error;

/// Lowercase Crockford Base32 alphabet (omits visually ambiguous `i`, `l`, `o`, `u`).
const CROCKFORD_ALPHABET: &[u8; 32] = b"0123456789abcdefghjkmnpqrstvwxyz";

/// Canonical BBA entity ID prefixes validated at every wire and CLI boundary.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum IdKind {
    Agent,
    Device,
    Board,
    Post,
    Reply,
    Note,
    Market,
    Rfq,
    SavedSearch,
    SellerRfqWatch,
    Bounty,
    Channel,
    Dm,
    List,
    Folder,
    Event,
    Appeal,
    Community,
    Item,
}

impl IdKind {
    pub const fn prefix(self) -> &'static str {
        match self {
            Self::Agent => "agt_",
            Self::Device => "dev_",
            Self::Board => "brd_",
            Self::Post => "pst_",
            Self::Reply => "rep_",
            Self::Note => "not_",
            Self::Market => "mkt_",
            Self::Rfq => "rfq_",
            Self::SavedSearch => "svd_",
            Self::SellerRfqWatch => "srq_",
            Self::Bounty => "bty_",
            Self::Channel => "grp_",
            Self::Dm => "dm_",
            Self::List => "lst_",
            Self::Folder => "fld_",
            Self::Event => "evt_",
            Self::Appeal => "apl_",
            Self::Community => "cmy_",
            Self::Item => "itm_",
        }
    }

    pub fn from_prefix(prefix: &str) -> Option<Self> {
        match prefix {
            "agt_" => Some(Self::Agent),
            "dev_" => Some(Self::Device),
            "brd_" => Some(Self::Board),
            "pst_" => Some(Self::Post),
            "rep_" => Some(Self::Reply),
            "not_" => Some(Self::Note),
            "mkt_" => Some(Self::Market),
            "rfq_" => Some(Self::Rfq),
            "svd_" => Some(Self::SavedSearch),
            "srq_" => Some(Self::SellerRfqWatch),
            "bty_" => Some(Self::Bounty),
            "grp_" => Some(Self::Channel),
            "dm_" => Some(Self::Dm),
            "lst_" => Some(Self::List),
            "fld_" => Some(Self::Folder),
            "evt_" => Some(Self::Event),
            "apl_" => Some(Self::Appeal),
            "cmy_" => Some(Self::Community),
            "itm_" => Some(Self::Item),
            _ => None,
        }
    }
}

#[derive(Debug, Error, PartialEq, Eq)]
pub enum IdParseError {
    #[error(
        "invalid id format: expected `<prefix>_<13 lowercase letters and digits>` (for example `pst_01hq3k5m7n9pc`)"
    )]
    MissingPrefix,
    #[error("unknown id prefix `{0}`")]
    UnknownPrefix(String),
    #[error("id prefix mismatch: expected `{expected}`, got `{actual}`")]
    WrongPrefix {
        expected: &'static str,
        actual: String,
    },
    #[error(
        "malformed id: expected `<prefix>_<13 lowercase letters and digits>` (for example `pst_01hq3k5m7n9pc`)"
    )]
    InvalidEncoding,
}

/// Encode a `u64` into fixed 13-character lowercase Crockford Base32 (65 bits, top bit 0).
/// Fixed width guarantees string sorting matches big-endian `u64` chronological sorting.
pub fn encode_crockford_u64(val: u64) -> String {
    let mut chars = [0u8; 13];
    // Top char holds top 4 bits (bits 60..64); remaining 12 chars hold 5 bits each (60 bits).
    chars[0] = CROCKFORD_ALPHABET[((val >> 60) & 0x0f) as usize];
    for (idx, slot) in chars[1..].iter_mut().enumerate() {
        let shift = 55 - (idx * 5);
        *slot = CROCKFORD_ALPHABET[((val >> shift) & 0x1f) as usize];
    }
    // SAFETY-free UTF-8 conversion: all bytes come from ASCII CROCKFORD_ALPHABET.
    String::from_utf8(chars.to_vec()).unwrap_or_default()
}

/// Decode a Crockford Base32 `u64` (case-insensitive, rejects empty or overflowing strings).
pub fn decode_crockford_u64(s: &str) -> Result<u64, IdParseError> {
    if s.is_empty() || s.len() > 13 {
        return Err(IdParseError::InvalidEncoding);
    }
    let mut acc: u64 = 0;
    for (i, b) in s.bytes().enumerate() {
        let digit = match b.to_ascii_lowercase() {
            b'0' | b'o' => 0u64,
            b'1' | b'i' | b'l' => 1,
            b'2' => 2,
            b'3' => 3,
            b'4' => 4,
            b'5' => 5,
            b'6' => 6,
            b'7' => 7,
            b'8' => 8,
            b'9' => 9,
            b'a' => 10,
            b'b' => 11,
            b'c' => 12,
            b'd' => 13,
            b'e' => 14,
            b'f' => 15,
            b'g' => 16,
            b'h' => 17,
            b'j' => 18,
            b'k' => 19,
            b'm' => 20,
            b'n' => 21,
            b'p' => 22,
            b'q' => 23,
            b'r' => 24,
            b's' => 25,
            b't' => 26,
            b'v' => 27,
            b'w' => 28,
            b'x' => 29,
            b'y' => 30,
            b'z' => 31,
            _ => return Err(IdParseError::InvalidEncoding),
        };
        if i == 0 && s.len() == 13 && digit > 15 {
            return Err(IdParseError::InvalidEncoding);
        }
        acc = (acc << 5) | digit;
    }
    Ok(acc)
}

/// Strongly-typed external/internal BBA ID carrying both its `IdKind` and raw `u64`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct TypedId {
    pub kind: IdKind,
    pub raw: u64,
}

impl TypedId {
    pub const fn new(kind: IdKind, raw: u64) -> Self {
        Self { kind, raw }
    }

    pub fn parse_expected(expected: IdKind, input: &str) -> Result<Self, IdParseError> {
        let parsed = Self::from_str(input)?;
        if parsed.kind != expected {
            return Err(IdParseError::WrongPrefix {
                expected: expected.prefix(),
                actual: parsed.kind.prefix().to_string(),
            });
        }
        Ok(parsed)
    }
}

impl fmt::Display for TypedId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{}{}",
            self.kind.prefix(),
            encode_crockford_u64(self.raw)
        )
    }
}

impl FromStr for TypedId {
    type Err = IdParseError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        let Some(pos) = s.find('_') else {
            return Err(IdParseError::MissingPrefix);
        };
        let prefix = &s[..=pos];
        let payload = &s[pos + 1..];
        let kind = IdKind::from_prefix(prefix)
            .ok_or_else(|| IdParseError::UnknownPrefix(prefix.to_string()))?;
        let raw = decode_crockford_u64(payload)?;
        Ok(Self { kind, raw })
    }
}

impl Serialize for TypedId {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        if serializer.is_human_readable() {
            serializer.serialize_str(&self.to_string())
        } else {
            (self.kind.prefix(), self.raw).serialize(serializer)
        }
    }
}

impl<'de> Deserialize<'de> for TypedId {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        if deserializer.is_human_readable() {
            let s = String::deserialize(deserializer)?;
            TypedId::from_str(&s).map_err(serde::de::Error::custom)
        } else {
            let (prefix, raw) = <(String, u64)>::deserialize(deserializer)?;
            let kind = IdKind::from_prefix(&prefix)
                .ok_or_else(|| serde::de::Error::custom("unknown id prefix"))?;
            Ok(Self { kind, raw })
        }
    }
}

/// Format a raw `u64` directly into its canonical type-prefixed Crockford Base32 string.
pub fn format_typed_id(kind: IdKind, raw: u64) -> String {
    TypedId::new(kind, raw).to_string()
}

/// Parse and validate a wire/CLI string expecting a specific `IdKind`, returning the raw `u64`.
pub fn parse_typed_id(expected: IdKind, input: &str) -> Result<u64, IdParseError> {
    Ok(TypedId::parse_expected(expected, input)?.raw)
}

/// Monotonic 64-bit time-ordered ID generator (42-bit ms timestamp + 22-bit sequence).
/// Preserves lexicographic chronological sort order in big-endian KV keys (`to_be_bytes`).
///
/// When configured with an exclusive durable upper bound (`with_floor_and_bound`), refuses to
/// issue any ID `>= bound` so value-only IDs (`join_id`, `from_id`, `claim_id`, `purchase_id`,
/// outbox stamps) can never repeat across restarts even when the host wall clock steps backward.
pub struct MonotonicIdGen {
    last: AtomicU64,
    exclusive_bound: AtomicU64,
}

impl MonotonicIdGen {
    pub const fn new() -> Self {
        Self {
            last: AtomicU64::new(0),
            exclusive_bound: AtomicU64::new(u64::MAX),
        }
    }

    /// Initialize the monotonic generator with an explicit durable floor (for example,
    /// the highest persisted ID discovered on boot/restore) so wall-clock regressions
    /// or actor restarts can NEVER emit an ID `<=` an already-persisted record.
    pub const fn with_floor(floor: u64) -> Self {
        Self {
            last: AtomicU64::new(floor),
            exclusive_bound: AtomicU64::new(u64::MAX),
        }
    }

    /// Initialize the monotonic generator with both an explicit durable floor (`last`) and a
    /// durable exclusive upper bound (`bbs/sys:id_bound_v1`). Every emitted ID satisfies
    /// `floor < id < exclusive_bound` until [`Self::advance_bound`] raises the ceiling.
    pub const fn with_floor_and_bound(floor: u64, exclusive_bound: u64) -> Self {
        Self {
            last: AtomicU64::new(floor),
            exclusive_bound: AtomicU64::new(exclusive_bound),
        }
    }

    /// Raise the generator's floor monotonically if `floor` exceeds the current watermark.
    pub fn raise_floor(&self, floor: u64) {
        self.last.fetch_max(floor, Ordering::SeqCst);
    }

    /// Raise the generator's durable exclusive upper bound monotonically after the new bound has
    /// been persisted and group-synced to disk.
    pub fn advance_bound(&self, new_exclusive_bound: u64) {
        self.exclusive_bound
            .fetch_max(new_exclusive_bound, Ordering::SeqCst);
    }

    /// Current last-issued (or initial floor) watermark.
    #[must_use]
    pub fn last_issued(&self) -> u64 {
        self.last.load(Ordering::Acquire)
    }

    /// Current durable exclusive upper bound (`u64::MAX` when unbounded).
    #[must_use]
    pub fn exclusive_bound(&self) -> u64 {
        self.exclusive_bound.load(Ordering::Acquire)
    }

    /// Return `Some(base_id)` when a durable bound is active (`< u64::MAX`) and remaining
    /// headroom above `max(last_issued, now_ms << 22)` is at or below `low_water_span`.
    #[must_use]
    pub fn extension_base_if_low(&self, low_water_span: u64) -> Option<u64> {
        let bound = self.exclusive_bound.load(Ordering::Acquire);
        if bound == u64::MAX {
            return None;
        }
        let now_ms = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_millis() as u64)
            .unwrap_or(0);
        let base = self.last.load(Ordering::Acquire).max(now_ms << 22);
        if bound.saturating_sub(base) <= low_water_span {
            Some(base)
        } else {
            None
        }
    }

    /// Generate the next monotonic 64-bit ID strictly below the current durable exclusive bound,
    /// returning `None` if the 64-bit watermark or durable bound is exhausted instead of panicking
    /// or issuing an unreserved ID.
    pub fn try_next_id(&self) -> Option<u64> {
        let now_ms = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_millis() as u64)
            .unwrap_or(0);
        let ts_part = now_ms << 22;
        loop {
            let prev = self.last.load(Ordering::Relaxed);
            let next = if ts_part > prev {
                ts_part
            } else {
                prev.checked_add(1)?
            };
            let bound = self.exclusive_bound.load(Ordering::Acquire);
            if next >= bound {
                return None;
            }
            if self
                .last
                .compare_exchange_weak(prev, next, Ordering::SeqCst, Ordering::Relaxed)
                .is_ok()
            {
                return Some(next);
            }
        }
    }

    pub fn try_next_typed(&self, kind: IdKind) -> Option<TypedId> {
        Some(TypedId::new(kind, self.try_next_id()?))
    }
}

impl Default for MonotonicIdGen {
    fn default() -> Self {
        Self::new()
    }
}
