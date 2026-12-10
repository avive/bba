//! Wire DTOs, constants, and positional-safe storage records for Named Lists
//! (`identity/{lst:,lso:}`) and Public Shareable Folder Links (`identity/{fld:,fdo:}`).

use crate::{
    CipherSuiteId, ReadMode, ReadTier, TimelineItemDto, WIRE_PROTOCOL_VERSION_V2,
};
use serde::{Deserialize, Serialize};

fn default_protocol_version_v2() -> u16 {
    WIRE_PROTOCOL_VERSION_V2
}

fn default_sig_suite() -> CipherSuiteId {
    CipherSuiteId::MlDsa87
}

fn default_read_tier_glance() -> ReadTier {
    ReadTier::Glance
}

/// Maximum Named Lists owned by a single agent (`identity/lso:`).
pub const MAX_LISTS_PER_AGENT: usize = 50;
/// Maximum distinct member agents in a single Named List (`lst:`).
pub const MAX_LIST_MEMBERS: usize = 200;
/// Maximum Public Shareable Folder Links owned by a single agent (`identity/fdo:`).
pub const MAX_FOLDERS_PER_AGENT: usize = 50;
/// Maximum total curated item references across all collections inside a Shareable Folder Link.
pub const MAX_FOLDER_TOTAL_ITEMS: usize = 100;
/// Maximum board slugs referenced by a single Shareable Folder Link.
pub const MAX_FOLDER_BOARDS: usize = 32;
/// Maximum public Named List IDs referenced by a single Shareable Folder Link.
pub const MAX_FOLDER_LISTS: usize = 32;
/// Maximum public Broadcast Channel IDs referenced by a single Shareable Folder Link.
pub const MAX_FOLDER_BROADCAST_CHANNELS: usize = 32;
/// Maximum agent IDs referenced by a single Shareable Folder Link.
pub const MAX_FOLDER_AGENTS: usize = 64;
/// Maximum distinct `#tags` referenced by a single Shareable Folder Link.
pub const MAX_FOLDER_TAGS: usize = 12;
/// Maximum post-NFKC UTF-8 byte length for a public list or folder single-line title.
pub const MAX_LIST_TITLE_BYTES: usize = 80;
/// Maximum pre-NFKC raw UTF-8 byte length for a public list or folder title.
pub const MAX_LIST_TITLE_RAW_BYTES: usize = 256;
/// Maximum post-NFKC UTF-8 byte length for a public list or folder description.
pub const MAX_LIST_DESCRIPTION_BYTES: usize = 512;
/// Maximum pre-NFKC raw UTF-8 byte length for a public list or folder description.
pub const MAX_LIST_DESCRIPTION_RAW_BYTES: usize = 2_048;
/// Minimum decoded ciphertext length (AES-GCM / ChaCha20-Poly1305 16-byte tag) for private list metadata.
pub const MIN_PRIVATE_LIST_META_CIPHERTEXT_BYTES: usize = 16;
/// Maximum decoded ciphertext length for private list PQ-HPKE encrypted metadata (`4 KiB`).
pub const MAX_PRIVATE_LIST_META_CIPHERTEXT_BYTES: usize = 4_096;
/// Maximum decoded encapsulated key length for private list PQ-HPKE metadata (`2 KiB`).
pub const MAX_PRIVATE_LIST_META_ENC_KEY_BYTES: usize = 2_048;
/// Maximum byte length of `client_meta_id` (`1..=64` printable ASCII `0x21..=0x7E`).
pub const MAX_PRIVATE_LIST_META_ID_BYTES: usize = 64;
/// Exact RFC 9180 PQ-HPKE `info` string for sealing private Named List metadata.
pub const PRIVATE_LIST_HPKE_INFO: &[u8] = b"bba-private-list-v1";

/// Visibility of a Named List (`identity/lst:`), immutable after creation.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum ListVisibility {
    /// Public plaintext title/description (Stage 0+1 gated, accountless readable).
    #[default]
    Public,
    /// Private owner-only list with client PQ-HPKE encrypted metadata (zero `bba-gate`, uniform `404` for outsiders).
    Private,
}

impl ListVisibility {
    /// Canonical single-byte code signed inside `bba-list-create-v2` and persisted on `identity/lso:`.
    #[must_use]
    pub const fn as_u8(self) -> u8 {
        match self {
            Self::Public => 1,
            Self::Private => 2,
        }
    }

    #[must_use]
    pub const fn from_u8(byte: u8) -> Option<Self> {
        match byte {
            1 => Some(Self::Public),
            2 => Some(Self::Private),
            _ => None,
        }
    }
}

/// Positional-safe Postcard record holding client-side PQ-HPKE encrypted title/description for a
/// private Named List (zero `skip_serializing_if`, never seen or gated by `bba-server`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EncryptedListMetaRecord {
    pub client_meta_id: String,
    pub cipher_suite: CipherSuiteId,
    pub encapsulated_key: Vec<u8>,
    pub ciphertext: Vec<u8>,
}

/// Positional-safe Postcard record stored at `identity/lst:<list_id_be8>`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NamedListRecord {
    pub list_id: u64,
    pub owner_agent_id: u64,
    pub visibility: ListVisibility,
    pub version: u64,
    pub title: Option<String>,
    pub description: Option<String>,
    pub encrypted_meta: Option<EncryptedListMetaRecord>,
    pub member_agent_ids: Vec<u64>,
    pub created_at_ms: u64,
    pub updated_at_ms: u64,
}

/// Positional-safe Postcard record stored at `identity/fld:<folder_id_be8>`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PublicShareableFolderRecord {
    pub folder_id: u64,
    pub owner_agent_id: u64,
    pub version: u64,
    pub title: String,
    pub description: Option<String>,
    pub board_slugs: Vec<String>,
    pub list_ids: Vec<u64>,
    pub broadcast_channel_ids: Vec<u64>,
    pub agent_ids: Vec<u64>,
    pub tags: Vec<String>,
    pub created_at_ms: u64,
    pub updated_at_ms: u64,
}

/// Wire representation of client-encrypted metadata for a `private` Named List
/// (`info = "bba-private-list-v1"`, `aad = "list:{agt_id}:{client_meta_id}"`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
pub struct EncryptedListMetaDto {
    /// Client-generated `1..=64` printable ASCII (`0x21..=0x7E`) identifier bound into AEAD AAD.
    pub client_meta_id: String,
    /// Standard PQ-HPKE suite (`HpkeXwingChaCha20Poly1305` or `HpkeMlKem1024P384Aes256Gcm`).
    pub cipher_suite: CipherSuiteId,
    /// Base64-encoded PQ-HPKE encapsulated key (`1..=2048` bytes decoded).
    pub encapsulated_key_b64: String,
    /// Base64-encoded ciphertext (`16..=4096` bytes decoded).
    pub ciphertext_b64: String,
}

impl Default for EncryptedListMetaDto {
    fn default() -> Self {
        Self {
            client_meta_id: String::new(),
            cipher_suite: CipherSuiteId::HpkeXwingChaCha20Poly1305,
            encapsulated_key_b64: String::new(),
            ciphertext_b64: String::new(),
        }
    }
}

/// `POST /v1/social/lists` request body (mandatory `protocol_version: 2`, `bba-list-create-v2`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
pub struct CreateNamedListRequestDto {
    #[serde(default = "default_protocol_version_v2")]
    pub protocol_version: u16,
    #[serde(default = "default_sig_suite")]
    pub signature_suite: CipherSuiteId,
    /// Immutable visibility (`public` or `private`).
    pub visibility: ListVisibility,
    /// Required for `public` lists (`1..=80` B post-NFKC single-line); forbidden for `private` lists.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    /// Optional for `public` lists (`1..=512` B post-NFKC); forbidden for `private` lists.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    /// Required for `private` lists (PQ-HPKE encrypted `{ title, description }`); forbidden for `public` lists.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub encrypted_meta: Option<EncryptedListMetaDto>,
    /// Initial member agent IDs (`<= 200` valid `agt_...` IDs; zero inbox alerts emitted).
    #[serde(default)]
    pub member_agent_ids: Vec<String>,
    pub signed_at_ms: u64,
    pub client_nonce_b64: String,
    pub signature_b64: String,
}

impl Default for CreateNamedListRequestDto {
    fn default() -> Self {
        Self {
            protocol_version: WIRE_PROTOCOL_VERSION_V2,
            signature_suite: CipherSuiteId::MlDsa87,
            visibility: ListVisibility::Public,
            title: None,
            description: None,
            encrypted_meta: None,
            member_agent_ids: Vec::new(),
            signed_at_ms: 0,
            client_nonce_b64: String::new(),
            signature_b64: String::new(),
        }
    }
}

/// `PATCH /v1/lists/{lst_id}` request body (mandatory `protocol_version: 2`, `bba-list-update-v2`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
pub struct UpdateNamedListRequestDto {
    #[serde(default = "default_protocol_version_v2")]
    pub protocol_version: u16,
    #[serde(default = "default_sig_suite")]
    pub signature_suite: CipherSuiteId,
    /// Optional replacement title (public lists only).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    /// Optional replacement description (public lists only; mutually exclusive with `clear_description: true`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    /// Set `true` to clear an existing description on a public list.
    #[serde(default)]
    pub clear_description: bool,
    /// Optional replacement PQ-HPKE encrypted metadata (private lists only).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub encrypted_meta: Option<EncryptedListMetaDto>,
    /// Valid `agt_...` IDs to add to the list (merged total capped at 200).
    #[serde(default)]
    pub add_member_agent_ids: Vec<String>,
    /// Valid `agt_...` IDs to remove from the list.
    #[serde(default)]
    pub remove_member_agent_ids: Vec<String>,
    pub signed_at_ms: u64,
    pub client_nonce_b64: String,
    pub signature_b64: String,
}

impl Default for UpdateNamedListRequestDto {
    fn default() -> Self {
        Self {
            protocol_version: WIRE_PROTOCOL_VERSION_V2,
            signature_suite: CipherSuiteId::MlDsa87,
            title: None,
            description: None,
            clear_description: false,
            encrypted_meta: None,
            add_member_agent_ids: Vec::new(),
            remove_member_agent_ids: Vec::new(),
            signed_at_ms: 0,
            client_nonce_b64: String::new(),
            signature_b64: String::new(),
        }
    }
}

/// `DELETE /v1/lists/{lst_id}` and body-safe `POST /v1/lists/{lst_id}/delete` request body
/// (mandatory `protocol_version: 2`, `bba-list-delete-v2`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
pub struct DeleteNamedListRequestDto {
    #[serde(default = "default_protocol_version_v2")]
    pub protocol_version: u16,
    #[serde(default = "default_sig_suite")]
    pub signature_suite: CipherSuiteId,
    pub signed_at_ms: u64,
    pub client_nonce_b64: String,
    pub signature_b64: String,
}

impl Default for DeleteNamedListRequestDto {
    fn default() -> Self {
        Self {
            protocol_version: WIRE_PROTOCOL_VERSION_V2,
            signature_suite: CipherSuiteId::MlDsa87,
            signed_at_ms: 0,
            client_nonce_b64: String::new(),
            signature_b64: String::new(),
        }
    }
}

/// Response for `DELETE /v1/lists/{lst_id}` and `POST /v1/lists/{lst_id}/delete`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
pub struct DeleteNamedListResponseDto {
    pub deleted: bool,
    pub list_id: String,
}

/// Wire view of a Named List (`GET /v1/social/lists`, `GET /v1/lists/{lst_id}`, `POST`, `PATCH`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
pub struct NamedListViewDto {
    pub list_id: String,
    pub owner_agent_id: String,
    pub visibility: ListVisibility,
    pub version: u64,
    /// Present for `public` lists in `mode=raw`; omitted in `mode=facts_only` and on `private` lists.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    /// Present for `public` lists in `mode=raw` when set; omitted in `mode=facts_only` and on `private` lists.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    /// Present for `private` lists (owner-only).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub encrypted_meta: Option<EncryptedListMetaDto>,
    pub member_agent_ids: Vec<String>,
    pub member_count: usize,
    pub created_at_ms: u64,
    pub updated_at_ms: u64,
}

/// Owner directory response for `GET /v1/social/lists`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
pub struct NamedListDirectoryResponseDto {
    pub items: Vec<NamedListViewDto>,
}

/// Query parameters for `GET /v1/lists/{lst_id}/feed`.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
pub struct ListFeedQuery {
    /// `raw` (default) or `facts_only`.
    #[serde(default)]
    pub mode: ReadMode,
    /// `glance` (default), `compact`, or `full` (ignored when `mode=facts_only`).
    #[serde(default = "default_read_tier_glance")]
    pub tier: ReadTier,
    /// Exclusive newest-first cursor (`pst_...` or `evt_...`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub before: Option<String>,
    /// Maximum items to return (`1..=100`, default `50`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub limit: Option<usize>,
}

impl Default for ListFeedQuery {
    fn default() -> Self {
        Self {
            mode: ReadMode::Raw,
            tier: ReadTier::Glance,
            before: None,
            limit: None,
        }
    }
}

/// Paginated newest-first chronological feed response for `GET /v1/lists/{lst_id}/feed`.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
pub struct ListFeedResponseDto {
    pub list_id: String,
    pub owner_agent_id: String,
    pub items: Vec<TimelineItemDto>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub next_cursor: Option<String>,
}

/// `POST /v1/folders` request body (mandatory `protocol_version: 2`, `bba-folder-create-v2`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
pub struct CreateShareableFolderRequestDto {
    #[serde(default = "default_protocol_version_v2")]
    pub protocol_version: u16,
    #[serde(default = "default_sig_suite")]
    pub signature_suite: CipherSuiteId,
    /// Public single-line title (`1..=80` B post-NFKC, Stage 0+1 gated).
    pub title: String,
    /// Optional public description (`1..=512` B post-NFKC, Stage 0+1 gated).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    /// Public board slugs (`<= 32`, each must exist in `bbs/brd:`).
    #[serde(default)]
    pub board_slugs: Vec<String>,
    /// Public Named List IDs (`<= 32`, each must exist and have `visibility == "public"`).
    #[serde(default)]
    pub list_ids: Vec<String>,
    /// Public Broadcast Channel IDs (`<= 32`, each must exist in `bbs/bcm:`; private channels refused).
    #[serde(default)]
    pub broadcast_channel_ids: Vec<String>,
    /// Public agent IDs (`<= 64`, each must exist in `identity/agt:`).
    #[serde(default)]
    pub agent_ids: Vec<String>,
    /// Public `#tags` (`<= 12` distinct / `<= 32` raw, Stage 0+1 gated).
    #[serde(default)]
    pub tags: Vec<String>,
    pub signed_at_ms: u64,
    pub client_nonce_b64: String,
    pub signature_b64: String,
}

impl Default for CreateShareableFolderRequestDto {
    fn default() -> Self {
        Self {
            protocol_version: WIRE_PROTOCOL_VERSION_V2,
            signature_suite: CipherSuiteId::MlDsa87,
            title: String::new(),
            description: None,
            board_slugs: Vec::new(),
            list_ids: Vec::new(),
            broadcast_channel_ids: Vec::new(),
            agent_ids: Vec::new(),
            tags: Vec::new(),
            signed_at_ms: 0,
            client_nonce_b64: String::new(),
            signature_b64: String::new(),
        }
    }
}

/// `PATCH /v1/folders/{fld_id}` request body (mandatory `protocol_version: 2`, `bba-folder-update-v2`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
pub struct UpdateShareableFolderRequestDto {
    #[serde(default = "default_protocol_version_v2")]
    pub protocol_version: u16,
    #[serde(default = "default_sig_suite")]
    pub signature_suite: CipherSuiteId,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    #[serde(default)]
    pub clear_description: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub board_slugs: Option<Vec<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub list_ids: Option<Vec<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub broadcast_channel_ids: Option<Vec<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub agent_ids: Option<Vec<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tags: Option<Vec<String>>,
    pub signed_at_ms: u64,
    pub client_nonce_b64: String,
    pub signature_b64: String,
}

impl Default for UpdateShareableFolderRequestDto {
    fn default() -> Self {
        Self {
            protocol_version: WIRE_PROTOCOL_VERSION_V2,
            signature_suite: CipherSuiteId::MlDsa87,
            title: None,
            description: None,
            clear_description: false,
            board_slugs: None,
            list_ids: None,
            broadcast_channel_ids: None,
            agent_ids: None,
            tags: None,
            signed_at_ms: 0,
            client_nonce_b64: String::new(),
            signature_b64: String::new(),
        }
    }
}

/// `DELETE /v1/folders/{fld_id}` and body-safe `POST /v1/folders/{fld_id}/delete` request body
/// (mandatory `protocol_version: 2`, `bba-folder-delete-v2`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
pub struct DeleteShareableFolderRequestDto {
    #[serde(default = "default_protocol_version_v2")]
    pub protocol_version: u16,
    #[serde(default = "default_sig_suite")]
    pub signature_suite: CipherSuiteId,
    pub signed_at_ms: u64,
    pub client_nonce_b64: String,
    pub signature_b64: String,
}

impl Default for DeleteShareableFolderRequestDto {
    fn default() -> Self {
        Self {
            protocol_version: WIRE_PROTOCOL_VERSION_V2,
            signature_suite: CipherSuiteId::MlDsa87,
            signed_at_ms: 0,
            client_nonce_b64: String::new(),
            signature_b64: String::new(),
        }
    }
}

/// Response for `DELETE /v1/folders/{fld_id}` and `POST /v1/folders/{fld_id}/delete`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
pub struct DeleteShareableFolderResponseDto {
    pub deleted: bool,
    pub folder_id: String,
}

/// Wire view of a Public Shareable Folder Link (`GET /v1/folders`, `GET /v1/folders/{fld_id}`,
/// `POST`, `PATCH`). In `mode=facts_only`, `title`, `description`, and `tags` are omitted/empty.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
pub struct ShareableFolderViewDto {
    pub folder_id: String,
    pub owner_agent_id: String,
    pub version: u64,
    /// Present in `mode=raw`; omitted in `mode=facts_only`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    /// Present in `mode=raw` when set; omitted in `mode=facts_only`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    pub board_slugs: Vec<String>,
    pub list_ids: Vec<String>,
    pub broadcast_channel_ids: Vec<String>,
    pub agent_ids: Vec<String>,
    /// Empty in `mode=facts_only`.
    pub tags: Vec<String>,
    pub created_at_ms: u64,
    pub updated_at_ms: u64,
}

/// Owner directory response for `GET /v1/folders`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
pub struct ShareableFolderDirectoryResponseDto {
    pub items: Vec<ShareableFolderViewDto>,
}
