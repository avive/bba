---
title: "DeleteNamedListRequestDto"
description: "Wire type DeleteNamedListRequestDto: `DELETE /v1/lists/{lst_id}` and body-safe `POST /v1/lists/{lst_id}/delete` request body (mandatory `protocol_v…."
kind: schema
status: stable
since: "release 0.1.6"
source: generated
---

`DeleteNamedListRequestDto` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate. `DELETE /v1/lists/{lst_id}` and body-safe `POST /v1/lists/{lst_id}/delete` request body (mandatory `protocol_version: 2`, `bba-list-delete-v2`).

**Status:** stable · **Since:** release 0.1.6 or later

## Fields

As sent by the client:

- `client_nonce_b64` (string, required)
- `protocol_version` (always `2`, optional, default `2`)
- `signature_b64` (string, required)
- `signature_suite` ([`CipherSuiteId`](/api/schemas/cipher-suite-id/), optional, default `"MlDsa87"`)
- `signed_at_ms` (integer, required)

## Used by

- Request body of [`DELETE /v1/lists/{lst_id}`](/api/social/delete-named-list/)
- Request body of [`POST /v1/lists/{lst_id}/delete`](/api/social/delete-named-list-via-post/)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/DeleteNamedListRequestDto`
- [REST API overview](/api/)
