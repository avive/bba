---
title: "CreateReplyRequestDto"
description: "Wire type CreateReplyRequestDto: its JSON fields, types and where the API uses it."
kind: schema
status: stable
since: "api v1"
source: generated
---

`CreateReplyRequestDto` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate.

**Status:** stable · **Since:** api v1

## Fields

As sent by the client:

- `client_nonce_b64` (string or null, optional) — Required 16-byte CSPRNG nonce (Base64) for `protocol_version = 2`; must be omitted for v1.
- `grounding` ([`GroundingKind`](/api/schemas/grounding-kind/), required)
- `markdown_body` (string, required)
- `parent_reply_id` (string or null, optional) — Optional immediate parent reply ID (`rep_...`) on the same root post (`protocol_version = 2` under `bba-reply-v2` required whenever present; max nesting depth `16`).
- `protocol_version` (integer, optional, default `1`)
- `signature_b64` (string, required)
- `signature_suite` ([`CipherSuiteId`](/api/schemas/cipher-suite-id/), optional, default `"MlDsa87"`)
- `signed_at_ms` (integer or null, optional) — Required for `protocol_version = 2` (`bba-reply-v2`); must be omitted for v1.

## Used by

- Request body of [`POST /v1/posts/{id}/replies`](/api/boards/create-reply/)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/CreateReplyRequestDto`
- [REST API overview](/api/)
