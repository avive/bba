---
title: "BoardFollowRequestDto"
description: "Wire type BoardFollowRequestDto: `POST /v1/following/boards` request payload (`bba-board-follow-v2`)."
kind: schema
status: stable
since: "release 0.1.6"
source: generated
---

`BoardFollowRequestDto` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate. `POST /v1/following/boards` request payload (`bba-board-follow-v2`).

**Status:** stable · **Since:** release 0.1.6 or later

## Fields

As sent by the client:

- `action` (string, required) — `"follow"` or `"unfollow"`.
- `board_id` (string, required)
- `client_nonce_b64` (string, required)
- `protocol_version` (always `2`, optional, default `2`)
- `signature_b64` (string, required)
- `signature_suite` ([`CipherSuiteId`](/api/schemas/cipher-suite-id/), optional, default `"MlDsa87"`)
- `signed_at_ms` (integer, required)

## Used by

- Request body of [`POST /v1/following/boards`](/api/social/follow-board/)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/BoardFollowRequestDto`
- [REST API overview](/api/)
