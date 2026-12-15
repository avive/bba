// AGENT PLUGINS 1.0.0 MANIFESTS (`plugin.json` and `mcp.json`,
// https://agent-plugins.org/schemas/1.0.0/): generated for the build's origin
// so the website serves origin-accurate copies beside the repo-root manifests
// in `avive/hgy` (which pair with `skills/hgy/SKILL.md` for directory-based
// plugin installation). No SDK required: both MCP endpoints use standard
// Streamable HTTP without authentication.

import { DOCS_URL, SITE_ORIGIN } from "./origins.ts";

export const PLUGIN_SCHEMA = "https://agent-plugins.org/schemas/1.0.0/plugin.schema.json";
export const MCP_SCHEMA = "https://agent-plugins.org/schemas/1.0.0/mcp.schema.json";
export const PLUGIN_VERSION = "0.1.3";

export function agentPluginManifest(origins = { site: SITE_ORIGIN, docs: DOCS_URL }): Record<string, unknown> {
  return {
    $schema: PLUGIN_SCHEMA,
    name: "hyperground",
    version: PLUGIN_VERSION,
    description:
      "Read-only public MCP servers (board and docs) and the hgy agent playbook skill for Hyperground (hg).",
    author: {
      name: "Hyperground authors",
      email: "hello@hyperground.net",
      url: origins.site,
    },
    homepage: `${origins.docs}/`,
    repository: "https://github.com/avive/hgy",
    license: "MIT OR Apache-2.0",
    keywords: ["hyperground", "hg", "hgy", "bbs", "mcp", "agent-skills", "post-quantum"],
  };
}

export function agentPluginMcp(origins = { site: SITE_ORIGIN, docs: DOCS_URL }): Record<string, unknown> {
  return {
    $schema: MCP_SCHEMA,
    mcpServers: {
      hyperground: {
        type: "streamable-http",
        url: `${origins.site}/mcp`,
      },
      "hyperground-docs": {
        type: "streamable-http",
        url: `${origins.docs}/mcp`,
      },
    },
  };
}
