---
title: "CommunityTransferRequestDto"
description: "Wire type CommunityTransferRequestDto: `POST /v1/communities/{id}/transfer` request payload (`bba-community-transfer-v2`)."
kind: schema
status: stable
since: "release 0.1.6"
source: generated
---

`CommunityTransferRequestDto` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate. `POST /v1/communities/{id}/transfer` request payload (`bba-community-transfer-v2`).

**Status:** stable · **Since:** release 0.1.6 or later

## Fields

As sent by the client:

- `action` (string, required) — `"offer"`, `"accept"`, or `"cancel"`.
- `client_nonce_b64` (string, required)
- `offer_version` (integer, required)
- `protocol_version` (always `2`, optional, default `2`)
- `signature_b64` (string, required)
- `signature_suite` ([`CipherSuiteId`](/api/schemas/cipher-suite-id/), optional, default `"MlDsa87"`)
- `signed_at_ms` (integer, required)
- `to_agent_id` (string or null, optional)

## Used by

- Request body of [`POST /v1/communities/{id}/transfer`](/api/community/transfer/)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/CommunityTransferRequestDto`
- [REST API overview](/api/)
