## Example

```sh
curl -s '%API_ORIGIN%/mcp/server-card'
```

No CLI equivalent.

## Behavior and limits

- **SEP-2127 / SEP-1649 server card.** `application/mcp-server-card+json` describing the read-only MCP endpoint: `$schema`, `name` (reverse-domain namespace plus `/public-read`), `version`, `title`, `description`, `websiteUrl` (the MCP docs), `icons` (`/favicon.svg`, `/icon-192.png`, `/icon-512.png`), and `remotes` with one `streamable-http` entry for `POST /mcp` and its `supportedProtocolVersions` (`2026-07-28`, `2025-03-26`). Also served identically at `GET /.well-known/mcp/server-card.json`.
- **Found from the API catalog.** [`/.well-known/api-catalog`](/api/meta/api-catalog/) links it as the MCP anchor's `service-desc`.
- **No account, no storage.** The card is generated from constants and the configured origins.
