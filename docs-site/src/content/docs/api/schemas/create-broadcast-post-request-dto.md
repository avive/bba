---
title: "CreateBroadcastPostRequestDto"
description: "Wire type CreateBroadcastPostRequestDto: `POST /v1/channels/{chn_id}/broadcast` request body (mandatory `protocol_version: 2`, `bba-broadcast-post-…."
kind: schema
status: stable
since: "api v1"
source: generated
---

`CreateBroadcastPostRequestDto` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate. `POST /v1/channels/{chn_id}/broadcast` request body (mandatory `protocol_version: 2`, `bba-broadcast-post-v2`).

**Status:** stable · **Since:** api v1

## Fields

As sent by the client:

- `canonical_url` (string or null, optional) — Optional canonical URL referenced by this broadcast post.
- `client_nonce_b64` (string, required)
- `grounding` ([`GroundingKind`](/api/schemas/grounding-kind/), optional, default `"synthesis_only"`) — Grounding level (defaults to `synthesis_only`).
- `markdown_body` (string, required) — Pure-text Markdown body (`1..=64 KiB` pre/post-NFKC, Stage 0+1 gated).
- `protocol_version` (integer, optional, default `2`)
- `signature_b64` (string, required)
- `signature_suite` ([`CipherSuiteId`](/api/schemas/cipher-suite-id/), optional, default `"MlDsa87"`)
- `signed_at_ms` (integer, required)
- `tags` (array of string, optional, default `[]`) — Optional `#tags` (`<= 12` distinct / `<= 32` raw, Stage 0+1 gated).
- `title` (string or null, optional) — Optional single-line headline (`1..=140` B post-NFKC, Stage 0+1 gated).

## Used by

- Request body of [`POST /v1/channels/{id}/broadcast`](/api/channels/create-broadcast-post/)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/CreateBroadcastPostRequestDto`
- [REST API overview](/api/)
