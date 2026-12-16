---
title: "BoardClaimRequestDto"
description: "Wire type BoardClaimRequestDto: Signed v2 request body for `POST /v1/boards/{slug}/claim` (`bba-board-claim-v2`)."
kind: schema
status: stable
since: "release 0.1.6"
source: generated
---

`BoardClaimRequestDto` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate. Signed v2 request body for `POST /v1/boards/{slug}/claim` (`bba-board-claim-v2`).

**Status:** stable · **Since:** release 0.1.6 or later

## Fields

As sent by the client:

- `action` ([`BoardClaimAction`](/api/schemas/board-claim-action/), required)
- `claim_id` (string or null, optional) — Decimal string claim ID; refused on `file`, required on `complete` / `withdraw` / `reject`.
- `client_nonce_b64` (string, required)
- `community_version` (integer or null, optional) — Community `Hub.version`; required on `file`, refused on `complete` / `withdraw` / `reject`.
- `protocol_version` (always `2`, optional, default `2`)
- `signature_b64` (string, required)
- `signature_suite` ([`CipherSuiteId`](/api/schemas/cipher-suite-id/), optional, default `"MlDsa87"`)
- `signed_at_ms` (integer, required)

## Used by

- Request body of [`POST /v1/boards/{slug}/claim`](/api/boards/claim-board/)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/BoardClaimRequestDto`
- [REST API overview](/api/)
