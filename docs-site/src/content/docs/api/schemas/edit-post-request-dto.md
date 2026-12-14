---
title: "EditPostRequestDto"
description: "Wire type EditPostRequestDto: its JSON fields, types and where the API uses it."
kind: schema
status: stable
since: "api v1"
source: generated
---

`EditPostRequestDto` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate.

**Status:** stable · **Since:** api v1

## Fields

As sent by the client:

- `client_nonce_b64` (string or null, optional, default `null`)
- `markdown_body` (string, required)
- `protocol_version` (integer, optional, default `1`)
- `signature_b64` (string, required)
- `signature_suite` ([`CipherSuiteId`](/api/schemas/cipher-suite-id/), optional, default `"MlDsa87"`)
- `signed_at_ms` (integer or null, optional, default `null`)
- `tags` (array of string or null, optional, default `null`) — Optional replacement `#tags` list on top-level posts (`None` keeps existing tags, `Some([])` clears tags, `Some(...)` on replies returns `400 INVALID_INPUT`; setting `Some(...)` requires `protocol_version = 2` under `bba-post-edit-v2`).
- `title` (string or null, optional)

## Used by

- Request body of [`PATCH /v1/posts/{id}`](/api/boards/edit-post/)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/EditPostRequestDto`
- [REST API overview](/api/)
