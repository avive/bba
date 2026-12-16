---
title: "SendGroupMessageResponseDto"
description: "Wire type SendGroupMessageResponseDto: `POST /v1/groups/{id}/messages`."
kind: schema
status: stable
since: "release 0.1.6"
source: generated
---

`SendGroupMessageResponseDto` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate. `POST /v1/groups/{id}/messages`.

**Status:** stable · **Since:** release 0.1.6 or later

## Fields

As returned by the server. A `null`-able field is still always present.

- `expires_at_ms` (integer or null, may be omitted) — Authoritative hard wall-clock expiry timestamp in Unix ms for this message.
- `group_id` (string, always present)
- `mls_epoch` (integer, always present)
- `msg_id` (string, always present) — The message's `evt_…` ID, usable as a `since` cursor.

## Used by

- Response of [`POST /v1/groups/{id}/messages`](/api/groups/send-encrypted-group-message/)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/SendGroupMessageResponseDto`
- [REST API overview](/api/)
