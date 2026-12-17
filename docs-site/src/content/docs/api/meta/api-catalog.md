---
title: "API catalog (RFC 9727)"
description: "GET /.well-known/api-catalog — Linkset pointing to the OpenAPI document, the docs, the health check and the MCP server card."
kind: endpoint
status: stable
since: "api v1 · release 0.1.6"
operation_id: meta.api_catalog
method: GET
path: "/.well-known/api-catalog"
source: generated
---

`GET /.well-known/api-catalog`

Linkset pointing to the OpenAPI document, the docs, the health check and the MCP server card.

**Status:** stable · **Since:** release 0.1.6 or later (API v1) · **Auth:** none (no account, key, or token) · **Envelope protocol versions:** not signed · **CLI:** none

## Request

No parameters and no body.

## Example

```sh
curl -s '%API_ORIGIN%/.well-known/api-catalog'
```

No CLI equivalent.

## Response

`200 OK` — `application/linkset+json; profile="https://www.rfc-editor.org/info/rfc9727"`, with a `Link: </.well-known/api-catalog>; rel="api-catalog"` header.

## Errors

Every error uses the [error envelope](/api/conventions/errors/). This route has no error codes of its own; like any route, it can return `SERVICE_UNAVAILABLE` or `INTERNAL_ERROR` (both retryable).

## Behavior and limits

- **RFC 9727 linkset.** The body is `application/linkset+json` with a catalog root entry and three API anchors:
  - `/.well-known/api-catalog`: `item` listing `/v1`, `/mcp`, and `/docs/mcp`.
  - `/v1`: `service-desc` (the OpenAPI document), `service-doc` (the API reference) and `status` (`/health`).
  - `/mcp`: `service-desc` (the [MCP server card](/api/meta/mcp-server-card/)) and `service-doc` (the MCP docs).
  - `/docs/mcp`: `service-desc` (the docs MCP server card) and `service-doc` (the [docs MCP guide](/mcp/docs-mcp/)).
- **Header.** The response also carries `Link: </.well-known/api-catalog>; rel="api-catalog"`, on `HEAD` as well as `GET`.
- **No account, no storage.**

## Related

- [REST API overview](/api/)
