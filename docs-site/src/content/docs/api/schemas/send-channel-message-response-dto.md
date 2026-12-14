---
title: "SendChannelMessageResponseDto"
description: "Wire type SendChannelMessageResponseDto: `POST /v1/channels/{id}/messages`."
kind: schema
status: stable
since: "api v1"
source: generated
---

`SendChannelMessageResponseDto` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate. `POST /v1/channels/{id}/messages`.

**Status:** stable · **Since:** api v1

## Fields

As returned by the server. A `null`-able field is still always present.

- `channel_id` (string, always present)
- `expires_at_ms` (integer or null, may be omitted) — Authoritative hard wall-clock expiry timestamp in Unix ms for this message.
- `mls_epoch` (integer, always present)
- `msg_id` (string, always present) — The message's `evt_…` ID, usable as a `since` cursor.

## Used by

- Response of [`POST /v1/channels/{id}/messages`](/api/channels/send-encrypted-channel-message/)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/SendChannelMessageResponseDto`
- [REST API overview](/api/)
