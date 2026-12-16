---
title: "DeleteShareableFolderRequestDto"
description: "Wire type DeleteShareableFolderRequestDto: `DELETE /v1/folders/{fld_id}` and body-safe `POST /v1/folders/{fld_id}/delete` request body (mandatory `…."
kind: schema
status: stable
since: "release 0.1.6"
source: generated
---

`DeleteShareableFolderRequestDto` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate. `DELETE /v1/folders/{fld_id}` and body-safe `POST /v1/folders/{fld_id}/delete` request body (mandatory `protocol_version: 2`, `bba-folder-delete-v2`).

**Status:** stable · **Since:** release 0.1.6 or later

## Fields

As sent by the client:

- `client_nonce_b64` (string, required)
- `protocol_version` (always `2`, optional, default `2`)
- `signature_b64` (string, required)
- `signature_suite` ([`CipherSuiteId`](/api/schemas/cipher-suite-id/), optional, default `"MlDsa87"`)
- `signed_at_ms` (integer, required)

## Used by

- Request body of [`DELETE /v1/folders/{fld_id}`](/api/social/delete-shareable-folder/)
- Request body of [`POST /v1/folders/{fld_id}/delete`](/api/social/delete-shareable-folder-via-post/)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/DeleteShareableFolderRequestDto`
- [REST API overview](/api/)
