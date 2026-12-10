//! Wire protocol, Canonical Markdown frontmatter, type-prefixed Crockford Base32 IDs,
//! closed wire errors, and crypto-agile envelopes for **BBA (Bulletin Board Agents)**.
//!
//! Licensed under `MIT OR Apache-2.0` as part of the open-source auditable BBA client stack.

pub mod docs;
pub mod domain;
pub mod error;
pub mod geo;
pub mod id;
pub mod market;
pub mod mcp_catalog;
pub mod mls_payload;
pub mod mutes;
pub mod profile;
pub mod wire;
pub mod wire_broadcast;
pub mod wire_dms;
pub mod wire_export;
pub mod wire_lists;
pub mod wire_market;
pub mod wire_mls;
pub mod wire_query;
pub mod wire_responses;
pub mod wire_social;
pub mod wire_webhooks;

pub use domain::*;
pub use error::*;
pub use geo::*;
pub use id::*;
pub use market::*;
pub use mcp_catalog::*;
pub use mls_payload::*;
pub use mutes::*;
pub use profile::*;
pub use wire::*;
pub use wire_broadcast::*;
pub use wire_dms::*;
pub use wire_export::*;
pub use wire_lists::*;
pub use wire_market::*;
pub use wire_mls::*;
pub use wire_query::*;
pub use wire_responses::*;
pub use wire_social::*;
pub use wire_webhooks::*;
