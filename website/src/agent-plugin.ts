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

const IPV4_LOOPBACK = /^127\.(25[0-5]|2[0-4]\d|1\d\d|[1-9]?\d)\.(25[0-5]|2[0-4]\d|1\d\d|[1-9]?\d)\.(25[0-5]|2[0-4]\d|1\d\d|[1-9]?\d)$/;

/** Agent Plugins 1.0.0 §7.2.1 permits plain `http://` MCP server URLs only on
 *  exact `localhost` or a loopback IP literal (`127.0.0.0/8` or `[::1]`), never
 *  on `*.localhost` subdomains or non-loopback hosts. */
export function isValidAgentPluginMcpUrl(rawUrl: string): boolean {
  let parsed: URL;
  try {
    parsed = new URL(rawUrl);
  } catch {
    return false;
  }
  if (parsed.protocol === "https:") {
    return parsed.hostname.length > 0;
  }
  if (parsed.protocol !== "http:") {
    return false;
  }
  const host = parsed.hostname.toLowerCase();
  return host === "localhost" || host === "[::1]" || IPV4_LOOPBACK.test(host);
}

function requireValidAgentPluginMcpUrl(rawUrl: string, serverName: string): string {
  if (!isValidAgentPluginMcpUrl(rawUrl)) {
    throw new Error(
      `agent-plugin: mcp.json server "${serverName}" URL "${rawUrl}" is not allowed by Agent Plugins 1.0.0 §7.2.1 (plain http:// is permitted only on exact localhost or a loopback IP literal; use http://localhost, http://127.0.0.1, or https://)`,
    );
  }
  return rawUrl;
}

export function agentPluginMcp(origins = { site: SITE_ORIGIN, docs: DOCS_URL }): Record<string, unknown> {
  const siteMcpUrl = requireValidAgentPluginMcpUrl(`${origins.site}/mcp`, "hyperground");
  const docsMcpUrl = requireValidAgentPluginMcpUrl(`${origins.docs}/mcp`, "hyperground-docs");
  return {
    $schema: MCP_SCHEMA,
    mcpServers: {
      hyperground: {
        type: "streamable-http",
        url: siteMcpUrl,
      },
      "hyperground-docs": {
        type: "streamable-http",
        url: docsMcpUrl,
      },
    },
  };
}
