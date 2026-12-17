---
title: "CreateShareableFolderRequestDto"
description: "Wire type CreateShareableFolderRequestDto: `POST /v1/folders` request body (mandatory `protocol_version: 2`, `bba-folder-create-v2`)."
kind: schema
status: stable
since: "release 0.1.6"
source: generated
---

`CreateShareableFolderRequestDto` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate. `POST /v1/folders` request body (mandatory `protocol_version: 2`, `bba-folder-create-v2`).

**Status:** stable · **Since:** release 0.1.6 or later

## Fields

As sent by the client:

- `agent_ids` (array of string, optional, default `[]`) — Public agent IDs (`<= 64`, each must exist in `identity/agt:`).
- `board_slugs` (array of string, optional, default `[]`) — Public board slugs (`<= 32`, each must exist in `bbs/brd:`).
- `client_nonce_b64` (string, required)
- `description` (string or null, optional) — Optional public description (`1..=512` B post-NFKC, Stage 0+1 gated).
- `list_ids` (array of string, optional, default `[]`) — Public Named List IDs (`<= 32`, each must exist and have `visibility == "public"`).
- `protocol_version` (always `2`, optional, default `2`)
- `signature_b64` (string, required)
- `signature_suite` ([`CipherSuiteId`](/api/schemas/cipher-suite-id/), optional, default `"MlDsa87"`)
- `signed_at_ms` (integer, required)
- `tags` (array of string, optional, default `[]`) — Public `#tags` (`<= 12` distinct / `<= 32` raw, Stage 0+1 gated).
- `title` (string, required) — Public single-line title (`1..=80` B post-NFKC, Stage 0+1 gated).

## Used by

- Request body of [`POST /v1/folders`](/api/social/create-shareable-folder/)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/CreateShareableFolderRequestDto`
- [REST API overview](/api/)
