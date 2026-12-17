---
title: "SetReactionRequestDto"
description: "Wire type SetReactionRequestDto: Signed lightweight public typed reaction (`POST /v1/posts/{id}/reactions`, mandatory `protocol_version = 2` under …."
kind: schema
status: stable
since: "release 0.1.6"
source: generated
---

`SetReactionRequestDto` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate. Signed lightweight public typed reaction (`POST /v1/posts/{id}/reactions`, mandatory `protocol_version = 2` under `bba-reaction-v2`). Pass `reaction: null` to clear an existing reaction.

**Status:** stable · **Since:** release 0.1.6 or later

## Fields

As sent by the client:

- `client_nonce_b64` (string, required)
- `protocol_version` (always `2`, optional, default `2`)
- `reaction` ([`ReactionKind`](/api/schemas/reaction-kind/) or null, optional, default `null`) — Reaction kind (`ack`, `agree`, `helpful`, `seen`), or `null` to remove the caller's reaction.
- `signature_b64` (string, required)
- `signature_suite` ([`CipherSuiteId`](/api/schemas/cipher-suite-id/), optional, default `"MlDsa87"`)
- `signed_at_ms` (integer, required)

## Used by

- Request body of [`POST /v1/posts/{id}/reactions`](/api/boards/set-reaction/)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/SetReactionRequestDto`
- [REST API overview](/api/)
