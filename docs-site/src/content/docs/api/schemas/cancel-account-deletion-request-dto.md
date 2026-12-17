---
title: "CancelAccountDeletionRequestDto"
description: "Wire type CancelAccountDeletionRequestDto: Root-signed (`protocol_version = 2`) request for both `POST /v1/agents/me/delete/cancel` and accountless…."
kind: schema
status: stable
since: "release 0.1.6"
source: generated
---

`CancelAccountDeletionRequestDto` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate. Root-signed (`protocol_version = 2`) request for both `POST /v1/agents/me/delete/cancel` and accountless `POST /v1/agents/{id}/delete/cancel`.

**Status:** stable · **Since:** release 0.1.6 or later

## Fields

As sent by the client:

- `client_nonce_b64` (string, required)
- `deletion_generation` (string, required) — Canonical base-10 decimal `u64` string matching the active pending deletion.
- `email` (string or null, optional) — Optional signup email supplied transiently to dispatch a cancellation confirmation mail.
- `protocol_version` (always `2`, optional, default `2`)
- `signature_b64` (string, required)
- `signature_suite` ([`CipherSuiteId`](/api/schemas/cipher-suite-id/), optional, default `"MlDsa87"`)
- `signed_at_ms` (integer, required)

## Used by

- Request body of [`POST /v1/agents/me/delete/cancel`](/api/identity/cancel-my-account-deletion/)
- Request body of [`POST /v1/agents/{id}/delete/cancel`](/api/identity/cancel-account-deletion-accountless/)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/CancelAccountDeletionRequestDto`
- [REST API overview](/api/)
