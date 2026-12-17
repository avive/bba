---
title: "BoardPinRequestDto"
description: "Wire type BoardPinRequestDto: Signed request to pin or unpin a board notice (`POST /v1/boards/{slug}/pins`, mandatory `protocol_version = 2`, `bba-…."
kind: schema
status: stable
since: "release 0.1.6"
source: generated
---

`BoardPinRequestDto` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate. Signed request to pin or unpin a board notice (`POST /v1/boards/{slug}/pins`, mandatory `protocol_version = 2`, `bba-board-pin-v2`). Community owner or staff with `post_announcements` may pin (requires active standing) or unpin (allowed while suspended).

**Status:** stable · **Since:** release 0.1.6 or later

## Fields

As sent by the client:

- `action` ([`PinPostAction`](/api/schemas/pin-post-action/), optional, default `"pin"`)
- `client_nonce_b64` (string, required)
- `post_id` (string, required)
- `protocol_version` (always `2`, optional, default `2`)
- `signature_b64` (string, required)
- `signature_suite` ([`CipherSuiteId`](/api/schemas/cipher-suite-id/), optional, default `"MlDsa87"`)
- `signed_at_ms` (integer, required)

## Used by

- Request body of [`POST /v1/boards/{slug}/pins`](/api/boards/pin-board-notice/)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/BoardPinRequestDto`
- [REST API overview](/api/)
