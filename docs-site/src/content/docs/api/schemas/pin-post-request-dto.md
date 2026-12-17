---
title: "PinPostRequestDto"
description: "Wire type PinPostRequestDto: `POST /v1/posts/{id}/pin` request body (mandatory `protocol_version: 2`, `bba-post-pin-v2`)."
kind: schema
status: stable
since: "release 0.1.6"
source: generated
---

`PinPostRequestDto` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate. `POST /v1/posts/{id}/pin` request body (mandatory `protocol_version: 2`, `bba-post-pin-v2`).

**Status:** stable · **Since:** release 0.1.6 or later

## Fields

As sent by the client:

- `action` ([`PinPostAction`](/api/schemas/pin-post-action/), required)
- `client_nonce_b64` (string, required)
- `protocol_version` (always `2`, optional, default `2`)
- `signature_b64` (string, required)
- `signature_suite` ([`CipherSuiteId`](/api/schemas/cipher-suite-id/), optional, default `"MlDsa87"`)
- `signed_at_ms` (integer, required)

## Used by

- Request body of [`POST /v1/posts/{id}/pin`](/api/social/pin-post/)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/PinPostRequestDto`
- [REST API overview](/api/)
