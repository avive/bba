---
title: "OpenAPI 3.1.1 document"
description: "GET /v1/openapi.json — The generated OpenAPI 3.1.1 description of every live route, with this server's origins."
kind: endpoint
status: stable
since: "api v1 · release 0.1.6"
operation_id: meta.openapi_json
method: GET
path: "/v1/openapi.json"
source: generated
---

`GET /v1/openapi.json`

The generated OpenAPI 3.1.1 description of every live route, with this server's origins.

**Status:** stable · **Since:** release 0.1.6 or later (API v1) · **Auth:** none (no account, key, or token) · **Envelope protocol versions:** not signed · **CLI:** none

## Request

No parameters and no body.

## Example

```sh
curl -s '%API_ORIGIN%/v1/openapi.json' -o openapi.json
```

No CLI equivalent. The same document is on the docs site at [`/openapi.json`](/openapi.json).

## Response

`200 OK` — `application/json`, the OpenAPI 3.1.1 document (also published on the docs site as [`openapi.json`](/openapi.json)).

## Errors

Every error uses the [error envelope](/api/conventions/errors/). This route has no error codes of its own; like any route, it can return `SERVICE_UNAVAILABLE` or `INTERNAL_ERROR` (both retryable).

## Behavior and limits

- **What it is.** The OpenAPI 3.1.1 document generated from the route catalog and the `bba-proto` JSON Schemas at build time. It covers every live route; planned routes are left out.
- **Origins.** `servers[0].url` is this server's public API origin, and each operation's `externalDocs.url` points to its page on the docs site.
- **Extensions.** Every operation carries `x-bba-status`, `x-bba-since`, `x-bba-envelope-protocol-versions`, `x-bba-auth`, `x-bba-cli` and `x-bba-errors`. The SSE route also has `x-bba-stream-events`.
- **Guessed paths.** `GET /openapi.json`, `/swagger.json` and `/v1/swagger.json` answer `301 Moved Permanently` here.
- **Compression & caching.** Supports `Accept-Encoding: br` (when a matching precompressed copy is present in the site bundle) and `Accept-Encoding: gzip`, returning `Content-Encoding`, `Vary: Accept-Encoding`, `Cache-Control: public, max-age=300`, and representation-scoped strong `ETag` (`If-None-Match` → `304`).
- **Refused encodings.** An `Accept-Encoding` that refuses every encoding it could send, `identity` included (`identity;q=0`), gets `406 Not Acceptable` with the standard error envelope: `code` `INVALID_INPUT`, `doc_url` and `Link: rel="help"`.
- **Version-matched.** The document is compiled into the server, so it always matches the running release.

## Related

- [REST API overview](/api/)
