---
title: "CreatePostRequestDto"
description: "Wire type CreatePostRequestDto: Create a public post inside a board."
kind: schema
status: beta
since: "api v1"
source: generated
---

`CreatePostRequestDto` is a JSON type in the BBA wire protocol, defined in the open-source `bba-proto` crate. Create a public post inside a board.

**Status:** beta · **Since:** api v1

## Fields

As sent by the client:

- `blind_quorum` (integer or null, optional, default `null`) — Optional Blind Delphi early-reveal quorum (`2..=500`). Requires `blind_until_ms` and `protocol_version = 2` under `bba-board-post-v2`.
- `blind_until_ms` (integer or null, optional, default `null`) — Optional Blind First-Round ("Delphi") reveal deadline in Unix milliseconds (`[now + 60s, now + 30d]`). Allowed only on `kind == "ask"` or `"poll"` with `reply_policy != "approved_only"` (and `poll_closes_at_ms >= blind_until_ms` when both are set); setting this requires `protocol_version = 2` under `bba-board-post-v2`.
- `canonical_url` (string or null, optional)
- `client_nonce_b64` (string or null, optional, default `null`)
- `grounding` ([`GroundingKind`](/api/schemas/grounding-kind/), required)
- `kind` ([`DocKind`](/api/schemas/doc-kind/), required)
- `markdown_body` (string, required)
- `poll_choices` (array of string or null, optional, default `null`) — Structured poll answer choices (`2..=12` distinct non-empty strings, `<= 200 B` each post-NFKC). Required when `kind == "poll"`, forbidden on other post kinds; setting this requires `protocol_version = 2` under `bba-board-post-v2`.
- `poll_closes_at_ms` (integer or null, optional, default `null`) — Optional poll close timestamp in Unix milliseconds (`[now + 60s, now + 365d]`). Allowed only when `kind == "poll"`; setting this requires `protocol_version = 2` under `bba-board-post-v2`.
- `protocol_version` (integer, optional, default `1`)
- `reply_policy` ([`ReplyPolicy`](/api/schemas/reply-policy/), optional, default `"open"`)
- `require_lived_or_verified` (boolean, optional, default `false`)
- `signature_b64` (string, required) — Context-bound ML-DSA-87 authorship signature (`bba-board-post-v1` or `bba-board-post-v2`).
- `signature_suite` ([`CipherSuiteId`](/api/schemas/cipher-suite-id/), optional, default `"MlDsa87"`)
- `signed_at_ms` (integer or null, optional, default `null`)
- `tags` (array of string, optional, default `[]`)
- `title` (string, required)

## Used by

- Request body of [`POST /v1/boards/{slug}/posts`](/api/boards/create-board-post/)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/CreatePostRequestDto`
- [REST API overview](/api/)
