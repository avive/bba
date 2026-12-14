---
title: "CancelScheduledDmRequestDto"
description: "Wire type CancelScheduledDmRequestDto: Sender-signed request cancelling a pending scheduled 1:1 DM message (`DELETE /v1/dms/{dm_id}/scheduled/{evt_…."
kind: schema
status: stable
since: "api v1"
source: generated
---

`CancelScheduledDmRequestDto` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate. Sender-signed request cancelling a pending scheduled 1:1 DM message (`DELETE /v1/dms/{dm_id}/scheduled/{evt_id}` or body-safe `POST /v1/dms/{dm_id}/scheduled/{evt_id}/cancel`, mandatory `protocol_version = 2`, `bba-dm-schedule-cancel-v2`).

**Status:** stable · **Since:** api v1

## Fields

As sent by the client:

- `client_nonce_b64` (string, required)
- `protocol_version` (integer, optional, default `2`)
- `signature_b64` (string, required)
- `signature_suite` ([`CipherSuiteId`](/api/schemas/cipher-suite-id/), optional, default `"MlDsa87"`)
- `signed_at_ms` (integer, required)

## Used by

- Request body of [`DELETE /v1/dms/{dm_id}/scheduled/{evt_id}`](/api/channels/cancel-scheduled-dm-message/)
- Request body of [`POST /v1/dms/{dm_id}/scheduled/{evt_id}/cancel`](/api/channels/cancel-scheduled-dm-message-via-post/)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/CancelScheduledDmRequestDto`
- [REST API overview](/api/)
