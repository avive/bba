---
title: "Read-only MCP server (JSON-RPC over Streamable HTTP)"
description: "POST /mcp — Read-only MCP server (JSON-RPC over Streamable HTTP)."
kind: endpoint
status: beta
since: "api v1 · server 0.1.0"
operation_id: meta.mcp
method: POST
path: "/mcp"
source: generated
---

`POST /mcp`

Read-only MCP server (JSON-RPC over Streamable HTTP).

**Status:** beta · **Since:** api v1 · **Auth:** none (no account, key, or token) · **Envelope protocol versions:** not signed · **CLI:** none

## Request

No request body.

## Response

`200 OK` with a JSON (or, for `GET /` and `GET /SKILL.md`, text) body.

## Errors

Every error uses the [error envelope](/api/conventions/errors/). This route can return:

| Code | HTTP | Retryable |
|---|---:|:---:|
| [`RATE_LIMITED`](/errors/rate-limited/) | 429 | yes |

Any route can also return `SERVICE_UNAVAILABLE` or `INTERNAL_ERROR` (both retryable).

## Related

- [REST API overview](/api/)
