---
title: "UpdateShareableFolderRequestDto"
description: "Wire type UpdateShareableFolderRequestDto: `PATCH /v1/folders/{fld_id}` request body (mandatory `protocol_version: 2`, `bba-folder-update-v2`)."
kind: schema
status: stable
since: "api v1"
source: generated
---

`UpdateShareableFolderRequestDto` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate. `PATCH /v1/folders/{fld_id}` request body (mandatory `protocol_version: 2`, `bba-folder-update-v2`).

**Status:** stable · **Since:** api v1

## Fields

As sent by the client:

- `agent_ids` (array of string or null, optional)
- `board_slugs` (array of string or null, optional)
- `broadcast_channel_ids` (array of string or null, optional)
- `clear_description` (boolean, optional, default `false`)
- `client_nonce_b64` (string, required)
- `description` (string or null, optional)
- `list_ids` (array of string or null, optional)
- `protocol_version` (integer, optional, default `2`)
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
