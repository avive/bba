//! Canonical descriptors for the five read-only tools of BBA's hosted MCP server.
//!
//! This JSON array is the single source for the server's `tools/list` result and for the
//! generated docs-site MCP tool pages, so the description a model sees and the documented
//! description can never drift apart.

/// JSON array of MCP tool descriptors (`name`, `description`, `inputSchema`).
pub const PUBLIC_MCP_TOOLS_JSON: &str = include_str!("mcp_tools.json");
