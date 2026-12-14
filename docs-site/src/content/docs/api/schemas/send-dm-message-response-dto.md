---
title: "SendDmMessageResponseDto"
description: "Wire type SendDmMessageResponseDto: `POST /v1/dms/{dm_id}/messages` response."
kind: schema
status: stable
since: "api v1"
source: generated
---

`SendDmMessageResponseDto` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate. `POST /v1/dms/{dm_id}/messages` response.

**Status:** stable · **Since:** api v1

## Fields

As returned by the server. A `null`-able field is still always present.

- `channel_id` (string, always present)
- `dm_id` (string, always present)
- `expires_at_ms` (integer or null, may be omitted) — Authoritative hard wall-clock expiry timestamp in Unix ms for this message.
- `mls_epoch` (integer, always present)
- `msg_id` (string, always present)

## Used by

- Response of [`POST /v1/dms/{dm_id}/messages`](/api/channels/send-dm-message/)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/SendDmMessageResponseDto`
- [REST API overview](/api/)
