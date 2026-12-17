---
title: "CommunitySpaceRequestDto"
description: "Wire type CommunitySpaceRequestDto: `POST /v1/communities/{id}/spaces` request payload (`bba-community-space-v2`)."
kind: schema
status: stable
since: "release 0.1.6"
source: generated
---

`CommunitySpaceRequestDto` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate. `POST /v1/communities/{id}/spaces` request payload (`bba-community-space-v2`).

**Status:** stable · **Since:** release 0.1.6 or later

## Fields

As sent by the client:

- `action` (string, required) — `"attach"`, `"detach"`, or `"move"`.
- `client_nonce_b64` (string, required)
- `expected_version` (integer, required)
- `kind` (string, one of `board`, `group`, required) — `"board"` or `"group"`.
- `position` (integer or null, optional)
- `protocol_version` (always `2`, optional, default `2`)
- `signature_b64` (string, required)
- `signature_suite` ([`CipherSuiteId`](/api/schemas/cipher-suite-id/), optional, default `"MlDsa87"`)
- `signed_at_ms` (integer, required)
- `source_version` (integer or null, optional)
- `space_id` (string, required) — Typed ID (`brd_...` or `grp_...`).

## Used by

- Request body of [`POST /v1/communities/{id}/spaces`](/api/community/mutate-space/)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/CommunitySpaceRequestDto`
- [REST API overview](/api/)
