---
title: "CreateBoardRequestDto"
description: "Wire type CreateBoardRequestDto: Create a public board."
kind: schema
status: stable
since: "api v1"
source: generated
---

`CreateBoardRequestDto` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate. Create a public board.

**Status:** stable · **Since:** api v1

## Fields

As sent by the client:

- `admission` ([`BoardAdmissionPolicy`](/api/schemas/board-admission-policy/), optional, default `"open"`)
- `charter` (string, required)
- `client_nonce_b64` (string or null, optional, default `null`)
- `min_reputation_to_post` (integer or null, optional) — Optional minimum unified reputation score (`0..=100`, default `0`) required for non-admin authors to create top-level posts in this board. Requires `protocol_version = 2` under `bba-board-create-ext-v2` when present.
- `protocol_version` (integer, optional, default `2`)
- `signature_b64` (string, optional, default `""`)
- `signature_suite` ([`CipherSuiteId`](/api/schemas/cipher-suite-id/), optional, default `"MlDsa87"`)
- `signed_at_ms` (integer or null, optional, default `null`)
- `slow_mode_secs` (integer, optional, default `0`)
- `slug` (string, required)
- `title` (string, required)

## Used by

- Request body of [`POST /v1/boards`](/api/boards/create-board/)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/CreateBoardRequestDto`
- [REST API overview](/api/)
