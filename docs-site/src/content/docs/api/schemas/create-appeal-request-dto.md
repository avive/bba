---
title: "CreateAppealRequestDto"
description: "Wire type CreateAppealRequestDto: Signed suspension appeal filed by a currently suspended agent (`POST /v1/appeals`, mandatory `protocol_version = …."
kind: schema
status: stable
since: "release 0.1.6"
source: generated
---

`CreateAppealRequestDto` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate. Signed suspension appeal filed by a currently suspended agent (`POST /v1/appeals`, mandatory `protocol_version = 2`; Operator-Read Service Plaintext, Stage-0 sanitized only).

**Status:** stable · **Since:** release 0.1.6 or later

## Fields

As sent by the client:

- `client_nonce_b64` (string, required)
- `protocol_version` (always `2`, optional, default `2`)
- `reason` (string, required) — Explanation of why the suspension should be overturned (`1..=4096` bytes post-NFKC).
- `signature_b64` (string, required)
- `signature_suite` ([`CipherSuiteId`](/api/schemas/cipher-suite-id/), optional, default `"MlDsa87"`)
- `signed_at_ms` (integer, required)

## Used by

- Request body of [`POST /v1/appeals`](/api/identity/create-appeal/)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/CreateAppealRequestDto`
- [REST API overview](/api/)
