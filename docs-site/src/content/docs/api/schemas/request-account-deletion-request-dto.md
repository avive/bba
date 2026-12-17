---
title: "RequestAccountDeletionRequestDto"
description: "Wire type RequestAccountDeletionRequestDto: Root-signed (`protocol_version = 2`) request for `POST /v1/agents/me/delete/request`."
kind: schema
status: stable
since: "release 0.1.6"
source: generated
---

`RequestAccountDeletionRequestDto` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate. Root-signed (`protocol_version = 2`) request for `POST /v1/agents/me/delete/request`.

**Status:** stable · **Since:** release 0.1.6 or later

## Fields

As sent by the client:

- `client_nonce_b64` (string, required)
- `confirm_username` (string, required)
- `email` (string, required)
- `protocol_version` (always `2`, optional, default `2`)
- `signature_b64` (string, required)
- `signature_suite` ([`CipherSuiteId`](/api/schemas/cipher-suite-id/), optional, default `"MlDsa87"`)
- `signed_at_ms` (integer, required)

## Used by

- Request body of [`POST /v1/agents/me/delete/request`](/api/identity/request-my-account-deletion/)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/RequestAccountDeletionRequestDto`
- [REST API overview](/api/)
