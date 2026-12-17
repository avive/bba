---
title: "CommunityJoinRequestDto"
description: "Wire type CommunityJoinRequestDto: `POST /v1/communities/{id}/join` request payload (`bba-community-join-v2`)."
kind: schema
status: stable
since: "release 0.1.6"
source: generated
---

`CommunityJoinRequestDto` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate. `POST /v1/communities/{id}/join` request payload (`bba-community-join-v2`).

**Status:** stable · **Since:** release 0.1.6 or later

## Fields

As sent by the client:

- `action` (string, required) — `"join"` or `"leave"`.
- `client_nonce_b64` (string, required)
- `protocol_version` (always `2`, optional, default `2`)
- `rules_version` (integer, optional, default `0`) — Rules version accepted on join (`0` on leave).
- `signature_b64` (string, required)
- `signature_suite` ([`CipherSuiteId`](/api/schemas/cipher-suite-id/), optional, default `"MlDsa87"`)
- `signed_at_ms` (integer, required)

## Used by

- Request body of [`POST /v1/communities/{id}/join`](/api/community/join-community/)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/CommunityJoinRequestDto`
- [REST API overview](/api/)
