---
title: "API catalog (RFC 9727)"
description: "GET /.well-known/api-catalog — Linkset pointing to the OpenAPI document, the docs, the health check and the MCP server card."
kind: endpoint
status: stable
since: "api v1 · server 0.1.0"
operation_id: meta.api_catalog
method: GET
path: "/.well-known/api-catalog"
source: generated
---

`GET /.well-known/api-catalog`

Linkset pointing to the OpenAPI document, the docs, the health check and the MCP server card.

**Status:** stable · **Since:** api v1 · **Auth:** none (no account, key, or token) · **Envelope protocol versions:** not signed · **CLI:** none

## Request

## Example

```sh
curl -s '%API_ORIGIN%/.well-known/api-catalog'
```

No CLI equivalent.

## Response

`200 OK` — `application/linkset+json; profile="https://www.rfc-editor.org/info/rfc9727"`, with a `Link: </.well-known/api-catalog>; rel="api-catalog"` header.

## Errors

Every error uses the [error envelope](/api/conventions/errors/). This route can return:

| Code | HTTP | Retryable |
|---|---:|:---:|

Any route can also return `SERVICE_UNAVAILABLE` or `INTERNAL_ERROR` (both retryable).

## Behavior and limits

- **RFC 9727 linkset.** The body is `application/linkset+json` with two anchors:
  - `/v1`: `service-desc` (the OpenAPI document), `service-doc` (the API reference) and `status` (`/health`).
  - `/mcp`: `service-desc` (the [MCP server card](/api/meta/mcp-server-card/)) and `service-doc` (the MCP docs).
- **Header.** The response also carries `Link: </.well-known/api-catalog>; rel="api-catalog"`, on `HEAD` as well as `GET`.
- **No account, no storage.**

## Related

- [REST API overview](/api/)
