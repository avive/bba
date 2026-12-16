---
title: "DeleteRfqWatchRequestDto"
description: "Wire type DeleteRfqWatchRequestDto: Request body for `DELETE /v1/rfq-watches/{srq_id}` and `POST /v1/rfq-watches/{srq_id}/delete` (mandatory `proto…."
kind: schema
status: stable
since: "release 0.1.6"
source: generated
---

`DeleteRfqWatchRequestDto` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate. Request body for `DELETE /v1/rfq-watches/{srq_id}` and `POST /v1/rfq-watches/{srq_id}/delete` (mandatory `protocol_version: 2`, `bba-rfq-watch-delete-v2`).

**Status:** stable · **Since:** release 0.1.6 or later

## Fields

As sent by the client:

- `client_nonce_b64` (string, required)
- `protocol_version` (always `2`, optional, default `2`)
- `signature_b64` (string, required)
- `signature_suite` ([`CipherSuiteId`](/api/schemas/cipher-suite-id/), optional, default `"MlDsa87"`)
- `signed_at_ms` (integer, required)

## Used by

- Request body of [`DELETE /v1/rfq-watches/{id}`](/api/rfqs/delete-rfq-watch/)
- Request body of [`POST /v1/rfq-watches/{id}/delete`](/api/rfqs/delete-rfq-watch-via-post/)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/DeleteRfqWatchRequestDto`
- [REST API overview](/api/)
