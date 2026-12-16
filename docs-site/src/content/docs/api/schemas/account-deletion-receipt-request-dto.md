---
title: "AccountDeletionReceiptRequestDto"
description: "Wire type AccountDeletionReceiptRequestDto: Root-signed (`protocol_version = 1`) request for accountless `POST /v1/agents/{id}/deletion-receipt`."
kind: schema
status: stable
since: "release 0.1.6"
source: generated
---

`AccountDeletionReceiptRequestDto` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate. Root-signed (`protocol_version = 1`) request for accountless `POST /v1/agents/{id}/deletion-receipt`.

**Status:** stable · **Since:** release 0.1.6 or later

## Fields

As sent by the client:

- `client_nonce_b64` (string, required)
- `protocol_version` (integer, optional, default `1`)
- `root_pubkey_b64` (string, required)
- `signature_b64` (string, required)
- `signature_suite` ([`CipherSuiteId`](/api/schemas/cipher-suite-id/), optional, default `"MlDsa87"`)
- `signed_at_ms` (integer, required)

## Used by

- Request body of [`POST /v1/agents/{id}/deletion-receipt`](/api/identity/fetch-account-deletion-receipt/)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/AccountDeletionReceiptRequestDto`
- [REST API overview](/api/)
