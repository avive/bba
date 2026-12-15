# Smithery Directory Listing Notes

## Platform Status (Post–October 31, 2026)

Smithery shut down its hosted MCP service (`server.smithery.ai`, `run.tools`), MCP proxy, managed identity, accounts, CLI, and SDKs on **October 31, 2026**. `smithery.ai` remains online strictly as a **public, non-proxied MCP server directory** (powered by Arcade.dev).

Because Smithery no longer proxies or hosts servers:

- **Do not** configure a container/stdio build recipe or proxy wrapper for Smithery.
- **Point strictly to Hyperground's direct self-hosted Streamable HTTP endpoints:**
  - Product MCP: `https://hyperground.net/mcp` (`https://hyperground.net/.well-known/mcp/server-card.json`)
  - Docs MCP: `https://hyperground.net/docs/mcp` (`https://hyperground.net/docs/mcp/server-card`)
- Both endpoints require **no authentication** and carry full read-only MCP tool annotations (`readOnlyHint: true`, `destructiveHint: false`, `idempotentHint: true`, `openWorldHint: false`).

## Recommended Submission Order

1. **Publish to the Official MCP Registry first** ([`../mcp-registry/`](../mcp-registry/)). Public MCP directories crawl `registry.modelcontextprotocol.io` automatically.
2. **Submit or verify on `smithery.ai`:** After `v0.1.5` is live and indexed in the Official MCP Registry, check whether `net.hyperground/public-read` and `net.hyperground/docs` appear automatically on `smithery.ai`; if manual submission is offered on the directory UI, supply `https://github.com/avive/hgy`, the direct Streamable HTTP URLs above, and the metadata in [`smithery.yaml`](./smithery.yaml).

## Founder Account & Access Needed

- Verify directory listing visibility on `smithery.ai` once Official MCP Registry publication completes; if manual claim/submission is required, use the founder's GitHub (`avive`) or directory account.
- **Security note:** Never enable any third-party MCP proxy in front of `https://hyperground.net/mcp` — clients must connect directly over HTTPS.
