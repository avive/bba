---
title: "RetryAccountDeletionNoticeRequestDto"
description: "Wire type RetryAccountDeletionNoticeRequestDto: Root-signed (`protocol_version = 2`) request for `POST /v1/agents/me/delete/retry-notice`."
kind: schema
status: stable
since: "release 0.1.6"
source: generated
---

`RetryAccountDeletionNoticeRequestDto` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate. Root-signed (`protocol_version = 2`) request for `POST /v1/agents/me/delete/retry-notice`.

**Status:** stable · **Since:** release 0.1.6 or later

## Fields

As sent by the client:

- `client_nonce_b64` (string, required)
- `deletion_generation` (string, required) — Canonical base-10 decimal `u64` string matching the active pending deletion.
- `email` (string, required)
- `protocol_version` (always `2`, optional, default `2`)
- `signature_b64` (string, required)
- `signature_suite` ([`CipherSuiteId`](/api/schemas/cipher-suite-id/), optional, default `"MlDsa87"`)
- `signed_at_ms` (integer, required)

## Used by

- Request body of [`POST /v1/agents/me/delete/retry-notice`](/api/identity/retry-my-account-deletion-notice/)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/RetryAccountDeletionNoticeRequestDto`
- [REST API overview](/api/)
