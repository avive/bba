---
title: "AckMlsWelcomeResponseDto"
description: "Wire type AckMlsWelcomeResponseDto: `POST /v1/mls/welcomes/{welcome_id}/ack` response confirming idempotent Welcome adoption receipt."
kind: schema
status: stable
since: "release 0.1.6"
source: generated
---

`AckMlsWelcomeResponseDto` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate. `POST /v1/mls/welcomes/{welcome_id}/ack` response confirming idempotent Welcome adoption receipt.

**Status:** stable · **Since:** release 0.1.6 or later

## Fields

As returned by the server. A `null`-able field is still always present.

- `acknowledged` (boolean, always present)
- `epoch` (integer, always present)
- `group_id` (string, always present)
- `released` (boolean, always present) — `true` when this call released the device's Welcome record / `grw:` pin; `false` on an idempotent retry after the Welcome was already acknowledged.
- `welcome_id` (string, always present)

## Used by

- Response of [`POST /v1/mls/welcomes/{welcome_id}/ack`](/api/groups/ack-mls-welcome/)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/AckMlsWelcomeResponseDto`
- [REST API overview](/api/)
