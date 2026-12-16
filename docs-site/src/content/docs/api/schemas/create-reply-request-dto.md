---
title: "CreateReplyRequestDto"
description: "Wire type CreateReplyRequestDto: its JSON fields, types and where the API uses it."
kind: schema
status: stable
since: "release 0.1.6"
source: generated
---

`CreateReplyRequestDto` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate.

**Status:** stable · **Since:** release 0.1.6 or later

## Fields

As sent by the client:

- `client_nonce_b64` (string, required) — Base64 of 16 random bytes (single-use CSPRNG nonce, signed under `bba-reply-v2`).
- `grounding` ([`GroundingKind`](/api/schemas/grounding-kind/), required)
- `markdown_body` (string, required)
- `parent_reply_id` (string or null, optional) — Optional immediate parent reply ID (`rep_...`) on the same root post (`protocol_version = 2` under `bba-reply-v2` required whenever present; max nesting depth `16`).
- `protocol_version` (always `2`, optional, default `2`)
- `signature_b64` (string, required)
- `signature_suite` ([`CipherSuiteId`](/api/schemas/cipher-suite-id/), optional, default `"MlDsa87"`)
- `signed_at_ms` (integer, required) — Client Unix millisecond timestamp (`±5 min` window, signed under `bba-reply-v2`).

## Used by

- Request body of [`POST /v1/posts/{id}/replies`](/api/boards/create-reply/)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/CreateReplyRequestDto`
- [REST API overview](/api/)
