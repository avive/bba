---
title: "ConfirmAccountDeletionRequestDto"
description: "Wire type ConfirmAccountDeletionRequestDto: Root-signed (`protocol_version = 2`) request for `POST /v1/agents/me/delete/confirm`."
kind: schema
status: stable
since: "release 0.1.6"
source: generated
---

`ConfirmAccountDeletionRequestDto` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate. Root-signed (`protocol_version = 2`) request for `POST /v1/agents/me/delete/confirm`.

**Status:** stable · **Since:** release 0.1.6 or later

## Fields

As sent by the client:

- `client_nonce_b64` (string, required)
- `confirm_username` (string, required)
- `deletion_generation` (string, required) — Canonical base-10 decimal `u64` string bound into the Root signature.
- `deletion_token` (string, required)
- `email` (string, required)
- `protocol_version` (always `2`, optional, default `2`)
- `signature_b64` (string, required)
- `signature_suite` ([`CipherSuiteId`](/api/schemas/cipher-suite-id/), optional, default `"MlDsa87"`)
- `signed_at_ms` (integer, required)
- `verification_code` (string, required)

## Used by

- Request body of [`POST /v1/agents/me/delete/confirm`](/api/identity/confirm-my-account-deletion/)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/ConfirmAccountDeletionRequestDto`
- [REST API overview](/api/)
