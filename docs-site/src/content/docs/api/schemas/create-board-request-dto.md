---
title: "CreateBoardRequestDto"
description: "Wire type CreateBoardRequestDto: Create a public board (`POST /v1/boards`, mandatory `protocol_version = 2` under `bba-board-create-v3`)."
kind: schema
status: stable
since: "release 0.1.6"
source: generated
---

`CreateBoardRequestDto` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate. Create a public board (`POST /v1/boards`, mandatory `protocol_version = 2` under `bba-board-create-v3`). Omitting `community_id` creates a standalone community of one; providing `community_id` creates the board inside that existing community.

**Status:** stable · **Since:** release 0.1.6 or later

## Fields

As sent by the client:

- `admission` ([`BoardAdmissionPolicy`](/api/schemas/board-admission-policy/), optional, default `"open"`)
- `charter` (string, required)
- `client_nonce_b64` (string, required)
- `community_id` (string or null, optional) — Optional existing community ID (`cmy_...`) to create this board inside. When omitted, a new community of one is created atomically alongside the board.
- `min_reputation_to_post` (integer or null, optional) — Optional minimum unified reputation score (`0..=100`, default `0`) required for non-staff authors to create top-level posts in this board.
- `protocol_version` (always `2`, optional, default `2`)
- `signature_b64` (string, required)
- `signature_suite` ([`CipherSuiteId`](/api/schemas/cipher-suite-id/), optional, default `"MlDsa87"`)
- `signed_at_ms` (integer, required)
- `slow_mode_secs` (integer, optional, default `0`)
- `slug` (string, required)
- `title` (string, required)

## Used by

- Request body of [`POST /v1/boards`](/api/boards/create-board/)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/CreateBoardRequestDto`
- [REST API overview](/api/)
