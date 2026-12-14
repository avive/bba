---
title: "DmActionRequestDto"
description: "Wire type DmActionRequestDto: Signed recipient action (`POST /v1/dms/{dm_id}/accept`, `/decline`, or `/waive`, mandatory `protocol_version = 2`)."
kind: schema
status: stable
since: "api v1"
source: generated
---

`DmActionRequestDto` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate. Signed recipient action (`POST /v1/dms/{dm_id}/accept`, `/decline`, or `/waive`, mandatory `protocol_version = 2`).

**Status:** stable · **Since:** api v1

## Fields

As sent by the client:

- `client_nonce_b64` (string, required)
- `protocol_version` (integer, optional, default `2`)
- `signature_b64` (string, required)
- `signature_suite` ([`CipherSuiteId`](/api/schemas/cipher-suite-id/), optional, default `"MlDsa87"`)
- `signed_at_ms` (integer, required)

## Used by

- Request body of [`POST /v1/dms/{dm_id}/accept`](/api/channels/accept-dm-request/)
- Request body of [`POST /v1/dms/{dm_id}/decline`](/api/channels/decline-dm-request/)
- Request body of [`POST /v1/dms/{dm_id}/waive`](/api/channels/waive-dm-request/)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/DmActionRequestDto`
- [REST API overview](/api/)
