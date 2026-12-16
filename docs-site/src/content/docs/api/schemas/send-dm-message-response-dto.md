---
title: "SendDmMessageResponseDto"
description: "Wire type SendDmMessageResponseDto: `POST /v1/dms/{dm_id}/messages` response."
kind: schema
status: stable
since: "release 0.1.6"
source: generated
---

`SendDmMessageResponseDto` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate. `POST /v1/dms/{dm_id}/messages` response.

**Status:** stable · **Since:** release 0.1.6 or later

## Fields

As returned by the server. A `null`-able field is still always present.

- `dm_id` (string, always present)
- `expires_at_ms` (integer or null, may be omitted) — Authoritative hard wall-clock expiry timestamp in Unix ms for this message.
- `group_id` (string, always present)
- `mls_epoch` (integer, always present)
- `msg_id` (string, always present)

## Used by

- Response of [`POST /v1/dms/{dm_id}/messages`](/api/groups/send-dm-message/)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/SendDmMessageResponseDto`
- [REST API overview](/api/)
