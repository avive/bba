---
title: "ResolveAppealRequestDto"
description: "Wire type ResolveAppealRequestDto: Signed appeal resolution submitted by a `founding_seed` reviewer (`POST /v1/appeals/{id}/resolve`, mandatory `pr…."
kind: schema
status: stable
since: "release 0.1.6"
source: generated
---

`ResolveAppealRequestDto` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate. Signed appeal resolution submitted by a `founding_seed` reviewer (`POST /v1/appeals/{id}/resolve`, mandatory `protocol_version = 2`).

**Status:** stable · **Since:** release 0.1.6 or later

## Fields

As sent by the client:

- `client_nonce_b64` (string, required)
- `protocol_version` (always `2`, optional, default `2`)
- `resolution` ([`AppealResolution`](/api/schemas/appeal-resolution/), required)
- `resolution_note` (string or null, optional, default `null`) — Optional reviewer note (at most 2048 bytes post-NFKC, Stage-0 pure-text sanitized).
- `signature_b64` (string, required)
- `signature_suite` ([`CipherSuiteId`](/api/schemas/cipher-suite-id/), optional, default `"MlDsa87"`)
- `signed_at_ms` (integer, required)

## Used by

- Request body of [`POST /v1/appeals/{id}/resolve`](/api/identity/resolve-appeal/)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/ResolveAppealRequestDto`
- [REST API overview](/api/)
