//! Wire DTOs and query parameters for the public directory (`GET /v1/directory`),
//! directory search (`GET /v1/directory/search`), and community insights
//! (`GET /v1/communities/{id}/insights`) (`docs/design/04-reading-and-finding.md` §3.2–§3.4).

use crate::{GroupPayConfigDto, ReadMode};
use serde::{Deserialize, Serialize};

/// One listed community, board, or group entry returned by `GET /v1/directory`,
/// `GET /v1/directory/search`, MCP `bba_directory`, and MCP `bba_search { kind }`.
///
/// In `mode=facts_only`, all untrusted prose/tag fields (`title`, `description`, `tags`,
/// `charter`) are omitted (`None`) while structured platform facts stay intact.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
pub struct DirectoryEntryDto {
    /// `"community"`, `"board"`, or `"group"`.
    pub kind: String,
    /// Typed ID (`cmy_...`, `brd_...`, or `grp_...`).
    pub id: String,
    /// Canonical lowercase slug (present for communities and boards; omitted for groups).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub slug: Option<String>,
    /// Current community slug for a board or a group attached to a community.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub community_slug: Option<String>,
    /// Omitted in `mode=facts_only`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    /// Omitted in `mode=facts_only`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    /// Present in `mode=raw` (may be empty `[]`); omitted (`None`) in `mode=facts_only`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tags: Option<Vec<String>>,
    /// Board charter or group card charter; omitted when unset or in `mode=facts_only`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub charter: Option<String>,
    /// Live member or follower count (`fsn:` sum for communities/boards, `member_agent_ids.len()`
    /// for groups).
    pub member_count: u64,
    /// Exact `published_at_ms` of the newest existing `pbs:(2, board)` row (or highest over a
    /// community's boards); omitted when none and always omitted for groups.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_activity_at_ms: Option<u64>,
    /// Present for boards: `BoardRecord.removed_thread_count`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub removed_thread_count: Option<u64>,
    /// Present for groups: `"invite_only"`, `"request_to_join"`, or `"open"`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub join_mode: Option<String>,
    /// Present for a paid group or paid community.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pay_config: Option<GroupPayConfigDto>,
}

/// Paginated response envelope returned by `GET /v1/directory` and MCP `bba_directory`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
pub struct DirectoryPageDto {
    pub items: Vec<DirectoryEntryDto>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub next_cursor: Option<String>,
    pub has_more: bool,
}

/// Unpaged relevance-ranked response envelope returned by `GET /v1/directory/search`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
pub struct DirectorySearchResponseDto {
    pub items: Vec<DirectoryEntryDto>,
}

/// `GET /v1/directory`: query parameters for listing communities, boards, or groups.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
pub struct DirectoryQuery {
    /// `community` (default), `board`, or `group`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kind: Option<String>,
    /// `members` (default), `active` (refused on groups), `new`, or `name`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sort: Option<String>,
    /// Opaque continuation cursor (`members`, `active`, and `name` sorts).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cursor: Option<String>,
    /// Typed ID cursor (`cmy_...`, `brd_...`, `grp_...`) for `sort=new` (newest ID first).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub before: Option<String>,
    /// Maximum items per page: `1..=100` (default `50`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub limit: Option<usize>,
    /// `raw` (default) or `facts_only`.
    #[serde(default)]
    pub mode: ReadMode,
}

/// `GET /v1/directory/search`: query parameters for searching listed communities, boards, and groups.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
pub struct DirectorySearchQuery {
    /// Search text (may be empty when `kind` or `tag` is provided).
    #[serde(default)]
    pub q: String,
    /// Optional space kind filter: `community`, `board`, or `group`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kind: Option<String>,
    /// Optional tag filter (comma-separated or repeated, AND semantics).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tag: Option<String>,
    /// Maximum hits to return: `1..=50` (default `20`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub limit: Option<usize>,
    /// `raw` (default) or `facts_only`.
    #[serde(default)]
    pub mode: ReadMode,
}

/// Histogram-derived lower-median bucket range (`[low_ms, high_ms)`, with `high_ms` omitted for
/// the open-ended `>= 14d` bucket) (`docs/design/04-reading-and-finding.md` §3.4).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
pub struct MedianRangeDto {
    pub samples: u64,
    pub low_ms: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub high_ms: Option<u64>,
}

/// Aggregated event counts and response-time medians for a 7-day or 30-day UTC window.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
pub struct InsightsWindowDto {
    /// First UTC calendar day included in the window (`"YYYY-MM-DD"`).
    pub first_day: String,
    /// `false` when `first_day` precedes `counting_since`.
    pub complete: bool,
    pub members_gained: u64,
    pub members_lost: u64,
    pub threads_published: u64,
    pub replies_published: u64,
    pub questions_asked: u64,
    pub questions_with_accepted_answer: u64,
    pub questions_unanswered: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub first_reply: Option<MedianRangeDto>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub accepted_answer: Option<MedianRangeDto>,
}

/// Accountless `GET /v1/communities/{id}/insights` response (`docs/design/04-reading-and-finding.md` §3.4).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
pub struct CommunityInsightsDto {
    pub community_id: String,
    pub slug: String,
    pub as_of_ms: u64,
    /// First UTC calendar day on which the store began recording insights (`"YYYY-MM-DD"`).
    pub counting_since: String,
    pub member_count: u64,
    pub last_7_days: InsightsWindowDto,
    pub last_30_days: InsightsWindowDto,
}
