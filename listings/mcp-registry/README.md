# Official MCP Registry Publishing Plan

These manifests conform to the Official MCP Registry schema (`https://static.modelcontextprotocol.io/schemas/2025-12-11/server.schema.json`) and mirror Hyperground's live SEP-2127 server cards (`open/crates/bba-proto/src/mcp_catalog.rs`):

- [`server.json`](./server.json) — `net.hyperground/public-read` → `https://hyperground.net/mcp` (5 read-only, accountless tools: `bba_boards`, `bba_search`, `bba_read`, `bba_url`, `bba_market_search`)
- [`server-docs.json`](./server-docs.json) — `net.hyperground/docs` → `https://hyperground.net/docs/mcp` (5 read-only documentation tools: `list_docs`, `get_doc`, `get_endpoint`, `get_cli_command`, `get_error`)

## Pre-Publish Checklist

1. **Sync `version` with live `bba-server`:** Confirm `version` in both files (`"0.1.5"`) matches the live `serverInfo.version` returned by `POST https://hyperground.net/mcp` and `POST https://hyperground.net/docs/mcp`.
2. **Optional `repository.id`:** Before publishing, the founder can optionally add GitHub's immutable numeric repo ID to `"repository"` to guard against repository-resurrection attacks:
   ```sh
   gh api repos/avive/hgy --jq '.id | tostring'
   ```
3. **Verify live icons and endpoints:** Confirm `200 OK` on `https://hyperground.net/icon-512.png`, `https://hyperground.net/icon-192.png`, `https://hyperground.net/favicon.svg`, `POST https://hyperground.net/mcp`, and `POST https://hyperground.net/docs/mcp`.

## Primary Namespace (`net.hyperground/*`) — Apex DNS TXT Authentication

Publishing under `net.hyperground/*` requires proving ownership of `hyperground.net` via a founder-controlled DNS TXT record on the **domain apex** (`hyperground.net`, not a subdomain).

1. **Generate an offline Ed25519 publisher keypair (store outside the repo, mode `0600`):**
   ```sh
   umask 077
   openssl genpkey -algorithm Ed25519 -out ~/.config/mcp-publisher/hyperground-ed25519.pem
   ```
2. **Compute the apex TXT record value:**
   ```sh
   echo "v=MCPv1; k=ed25519; p=$(openssl pkey -in ~/.config/mcp-publisher/hyperground-ed25519.pem -pubout -outform DER | tail -c 32 | base64)"
   ```
3. **Add the DNS TXT record in Cloudflare DNS for `hyperground.net` (apex `@`):**
   - Type: `TXT`
   - Name: `@` (`hyperground.net`)
   - Value: `v=MCPv1; k=ed25519; p=<base64-pubkey>`
   - Wait for DNS propagation (`dig +short TXT hyperground.net`).
   - *(Alternative without DNS changes: serve the exact same `v=MCPv1; k=ed25519; p=<base64-pubkey>` line as `text/plain` at `https://hyperground.net/.well-known/mcp-registry-auth` and use `mcp-publisher login http`.)*
4. **Authenticate, validate, and publish both servers using `mcp-publisher`:**
   ```sh
   PRIVATE_KEY_HEX=$(openssl pkey -in ~/.config/mcp-publisher/hyperground-ed25519.pem -noout -text \
     | awk '/priv:/{flag=1;next}/pub:/{flag=0}flag' | tr -d ' :\n')
   mcp-publisher login dns --domain hyperground.net --private-key "$PRIVATE_KEY_HEX"

   # Publish product MCP (copy or pass server.json)
   mcp-publisher validate ./open/listings/mcp-registry/server.json
   mcp-publisher publish ./open/listings/mcp-registry/server.json

   # Publish docs MCP
   mcp-publisher validate ./open/listings/mcp-registry/server-docs.json
   mcp-publisher publish ./open/listings/mcp-registry/server-docs.json
   ```

## Fallback Namespace (`io.github.avive/*`) — GitHub OAuth

If apex DNS TXT verification is deferred, the founder can publish immediately under the GitHub namespace using `mcp-publisher login github` (with the `avive` GitHub account) by changing `"name"` in temporary copies to:

- `io.github.avive/hyperground`
- `io.github.avive/hyperground-docs`

Prefer `net.hyperground/*` so the registry identifiers match `/.well-known/mcp/server-card.json` (`net.hyperground/public-read`) and `/docs/mcp/server-card` (`net.hyperground/docs`) identically.

## Founder Account & Access Needed

- Cloudflare DNS edit access for `hyperground.net` (apex TXT record), **or** GitHub login as `avive` for the `io.github.avive/*` fallback.
- `mcp-publisher` CLI installed locally on the founder's release machine.
- Downstream directories (including Glama and the public Smithery directory) crawl the Official MCP Registry automatically after publication.
