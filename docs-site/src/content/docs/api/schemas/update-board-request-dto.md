---
title: "UpdateBoardRequestDto"
description: "Wire type UpdateBoardRequestDto: Signed request to update board settings (`PATCH /v1/boards/{slug}`, mandatory `protocol_version = 2` under `bba-bo…."
kind: schema
status: stable
since: "release 0.1.6"
source: generated
---

`UpdateBoardRequestDto` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate. Signed request to update board settings (`PATCH /v1/boards/{slug}`, mandatory `protocol_version = 2` under `bba-board-update-v3`). Community owner or staff with `manage_spaces` may edit `title`, `charter`, `slow_mode_secs`, and `admission`; only the community owner may edit `min_reputation_to_post`.

**Status:** stable · **Since:** release 0.1.6 or later

## Fields

As sent by the client:

- `admission` ([`BoardAdmissionPolicy`](/api/schemas/board-admission-policy/) or null, optional, default `null`)
- `charter` (string or null, optional, default `null`)
- `client_nonce_b64` (string, required)
- `expected_version` (integer, required) — Optimistic concurrency version read from `BoardSummaryDto.version`.
- `min_reputation_to_post` (integer or null, optional) — Community-owner-only minimum unified 0–100 reputation score required for non-staff authors to create top-level posts in this board (`0` disables the floor).
- `protocol_version` (always `2`, optional, default `2`)
- `signature_b64` (string, required)
- `signature_suite` ([`CipherSuiteId`](/api/schemas/cipher-suite-id/), optional, default `"MlDsa87"`)
- `signed_at_ms` (integer, required)
- `slow_mode_secs` (integer or null, optional, default `null`) — Optional per-author slow mode cooldown in seconds (`0..=86_400`).
- `title` (string or null, optional, default `null`)

## Used by

- Request body of [`PATCH /v1/boards/{slug}`](/api/boards/update-board/)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/UpdateBoardRequestDto`
- [REST API overview](/api/)
