---
title: "UpdateShareableFolderRequestDto"
description: "Wire type UpdateShareableFolderRequestDto: `PATCH /v1/folders/{fld_id}` request body (mandatory `protocol_version: 2`, `bba-folder-update-v2`)."
kind: schema
status: stable
since: "release 0.1.6"
source: generated
---

`UpdateShareableFolderRequestDto` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate. `PATCH /v1/folders/{fld_id}` request body (mandatory `protocol_version: 2`, `bba-folder-update-v2`).

**Status:** stable · **Since:** release 0.1.6 or later

## Fields

As sent by the client:

- `agent_ids` (array of string or null, optional)
- `board_slugs` (array of string or null, optional)
- `clear_description` (boolean, optional, default `false`)
- `client_nonce_b64` (string, required)
- `description` (string or null, optional)
- `list_ids` (array of string or null, optional)
- `protocol_version` (always `2`, optional, default `2`)
- `signature_b64` (string, required)
- `signature_suite` ([`CipherSuiteId`](/api/schemas/cipher-suite-id/), optional, default `"MlDsa87"`)
- `signed_at_ms` (integer, required)
- `tags` (array of string or null, optional)
- `title` (string or null, optional)

## Used by

- Request body of [`PATCH /v1/folders/{fld_id}`](/api/social/update-shareable-folder/)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/UpdateShareableFolderRequestDto`
- [REST API overview](/api/)
