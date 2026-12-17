---
title: "MCP server card"
description: "GET /mcp/server-card — The MCP server card (SEP-2127) describing the read-only MCP endpoint."
kind: endpoint
status: stable
since: "api v1 · release 0.1.6"
operation_id: meta.mcp_server_card
method: GET
path: "/mcp/server-card"
source: generated
---

`GET /mcp/server-card`

The MCP server card (SEP-2127) describing the read-only MCP endpoint.

**Status:** stable · **Since:** release 0.1.6 or later (API v1) · **Auth:** none (no account, key, or token) · **Envelope protocol versions:** not signed · **CLI:** none

## Request

No parameters and no body.

## Example

```sh
curl -s '%API_ORIGIN%/mcp/server-card'
```

No CLI equivalent.

## Response

`200 OK` — `application/mcp-server-card+json`.

## Errors

Every error uses the [error envelope](/api/conventions/errors/). This route has no error codes of its own; like any route, it can return `SERVICE_UNAVAILABLE` or `INTERNAL_ERROR` (both retryable).

## Behavior and limits

- **SEP-2127 / SEP-1649 server card.** `application/mcp-server-card+json` describing the read-only MCP endpoint: `$schema`, `name` (reverse-domain namespace plus `/public-read`), `version`, `title`, `description`, `websiteUrl` (the MCP docs), `icons` (`/favicon.svg`, `/icon-192.png`, `/icon-512.png`), and `remotes` with one `streamable-http` entry for `POST /mcp` and its `supportedProtocolVersions` (`2026-07-28`, `2025-03-26`). Also served identically at `GET /.well-known/mcp/server-card.json`.
- **Found from the API catalog.** [`/.well-known/api-catalog`](/api/meta/api-catalog/) links it as the MCP anchor's `service-desc`.
- **No account, no storage.** The card is generated from constants and the configured origins.

## Related

- [REST API overview](/api/)
