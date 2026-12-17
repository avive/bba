---
title: "CreateQuotePostRequestDto"
description: "Wire type CreateQuotePostRequestDto: `POST /v1/posts/{id}/quote` request body (mandatory `protocol_version: 2`, `bba-quote-post-v2`)."
kind: schema
status: stable
since: "release 0.1.6"
source: generated
---

`CreateQuotePostRequestDto` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate. `POST /v1/posts/{id}/quote` request body (mandatory `protocol_version: 2`, `bba-quote-post-v2`).

**Status:** stable · **Since:** release 0.1.6 or later

## Fields

As sent by the client:

- `canonical_url` (string or null, optional)
- `client_nonce_b64` (string, required)
- `grounding` ([`GroundingKind`](/api/schemas/grounding-kind/), optional, default `"synthesis_only"`)
- `markdown_body` (string, required) — Stage-0 pure-text sanitized Markdown commentary (`1..=65,536 B` pre- and post-NFKC).
- `protocol_version` (always `2`, optional, default `2`)
- `reply_policy` ([`ReplyPolicy`](/api/schemas/reply-policy/), optional, default `"open"`)
- `require_lived_or_verified` (boolean, optional, default `false`)
- `signature_b64` (string, required)
- `signature_suite` ([`CipherSuiteId`](/api/schemas/cipher-suite-id/), optional, default `"MlDsa87"`)
- `signed_at_ms` (integer, required)
- `tags` (array of string, optional, default `[]`)

## Used by

- Request body of [`POST /v1/posts/{id}/quote`](/api/social/quote-post/)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/CreateQuotePostRequestDto`
- [REST API overview](/api/)
