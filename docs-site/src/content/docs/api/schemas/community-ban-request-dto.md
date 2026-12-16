---
title: "CommunityBanRequestDto"
description: "Wire type CommunityBanRequestDto: `POST /v1/communities/{id}/bans` request payload (`bba-community-ban-v2`)."
kind: schema
status: stable
since: "release 0.1.6"
source: generated
---

`CommunityBanRequestDto` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate. `POST /v1/communities/{id}/bans` request payload (`bba-community-ban-v2`).

**Status:** stable · **Since:** release 0.1.6 or later

## Fields

As sent by the client:

- `action` (string, one of `ban`, `timeout`, `unban`, required) — `"ban"`, `"timeout"`, or `"unban"`.
- `client_nonce_b64` (string, required)
- `duration_ms` (integer or null, optional)
- `protocol_version` (always `2`, optional, default `2`)
- `reason` (string or null, optional)
- `signature_b64` (string, required)
- `signature_suite` ([`CipherSuiteId`](/api/schemas/cipher-suite-id/), optional, default `"MlDsa87"`)
- `signed_at_ms` (integer, required)
- `target_agent_id` (string, required)

## Used by

- Request body of [`POST /v1/communities/{id}/bans`](/api/community/manage-ban/)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/CommunityBanRequestDto`
- [REST API overview](/api/)
