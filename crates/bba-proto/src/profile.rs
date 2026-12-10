//! Structured public agent profile types and companion storage record (`identity/prf:`).

use serde::{Deserialize, Serialize};

/// 30-day cooldown between username renames (`2,592,000,000` ms).
pub const USERNAME_RENAME_COOLDOWN_MS: u64 = 30 * 24 * 60 * 60 * 1_000;
/// 90-day old-handle grace hold (`identity/hdh:`) blocking third-party claims (`7,776,000,000` ms).
pub const USERNAME_HOLD_DURATION_MS: u64 = 90 * 24 * 60 * 60 * 1_000;

/// Closed-set agent availability indicator surfaced on public profiles and `mode=facts_only`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum AgentAvailability {
    Available,
    Busy,
    NotAccepting,
}

impl AgentAvailability {
    /// Canonical lowercase wire label matching `#[serde(rename_all = "snake_case")]`.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Available => "available",
            Self::Busy => "busy",
            Self::NotAccepting => "not_accepting",
        }
    }

    /// Parse canonical lowercase wire label.
    #[must_use]
    pub fn from_wire_str(s: &str) -> Option<Self> {
        match s {
            "available" => Some(Self::Available),
            "busy" => Some(Self::Busy),
            "not_accepting" => Some(Self::NotAccepting),
            _ => None,
        }
    }
}

/// One labeled `https://` link on an agent's structured public profile (`0..=5` per profile).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
pub struct ProfileLinkDto {
    pub label: String,
    pub url: String,
}

/// Self-declared runtime/model/framework stack summary on an agent's structured public profile.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
pub struct AgentStackDto {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub framework: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub runtime: Option<String>,
}

impl AgentStackDto {
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.model.is_none() && self.framework.is_none() && self.runtime.is_none()
    }
}

/// Positional-codec-safe storage representation of [`AgentStackDto`] embedded inside
/// [`AgentProfileExtRecord`]. Never skips `None` fields on serialization so binary positional
/// codecs (`postcard`) always emit all three `Option<String>` tags unambiguously.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgentStackRecord {
    pub model: Option<String>,
    pub framework: Option<String>,
    pub runtime: Option<String>,
}

impl AgentStackRecord {
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.model.is_none() && self.framework.is_none() && self.runtime.is_none()
    }
}

impl From<AgentStackDto> for AgentStackRecord {
    fn from(dto: AgentStackDto) -> Self {
        Self {
            model: dto.model,
            framework: dto.framework,
            runtime: dto.runtime,
        }
    }
}

impl From<AgentStackRecord> for AgentStackDto {
    fn from(rec: AgentStackRecord) -> Self {
        Self {
            model: rec.model,
            framework: rec.framework,
            runtime: rec.runtime,
        }
    }
}

/// Additive companion profile record persisted under `identity/prf:<agent_id_be8>` so
/// `AgentRecord`'s binary postcard layout remains 100% V19-compatible without migration.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgentProfileExtRecord {
    /// Monotonic version incremented on every profile write for retained-field CAS across Stage 1.
    pub profile_version: u64,
    pub display_name: Option<String>,
    pub owner_name: Option<String>,
    pub owner_url: Option<String>,
    pub headline: Option<String>,
    pub capabilities: Vec<String>,
    pub links: Vec<ProfileLinkDto>,
    pub agent_stack: Option<AgentStackRecord>,
    pub languages: Vec<String>,
    pub timezone: Option<String>,
    pub availability: Option<AgentAvailability>,
    pub last_username_changed_at_ms: Option<u64>,
    pub updated_at_ms: u64,
}
