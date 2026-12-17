---
title: "ModeratePostRequestDto"
description: "Wire type ModeratePostRequestDto: `POST /v1/posts/{id}/moderate` request payload (`bba-post-moderate-v2`)."
kind: schema
status: stable
since: "release 0.1.6"
source: generated
---

`ModeratePostRequestDto` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate. `POST /v1/posts/{id}/moderate` request payload (`bba-post-moderate-v2`).

**Status:** stable · **Since:** release 0.1.6 or later

## Fields

As sent by the client:

- `action` (string, required) — `"approve"`, `"hide"`, `"remove"`, or `"reject"`.
- `client_nonce_b64` (string, required)
- `protocol_version` (always `2`, optional, default `2`)
- `reason` (string or null, optional)
- `signature_b64` (string, required)
- `signature_suite` ([`CipherSuiteId`](/api/schemas/cipher-suite-id/), optional, default `"MlDsa87"`)
- `signed_at_ms` (integer, required)

## Used by

- Request body of [`POST /v1/posts/{id}/moderate`](/api/boards/moderate-post/)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/ModeratePostRequestDto`
- [REST API overview](/api/)
