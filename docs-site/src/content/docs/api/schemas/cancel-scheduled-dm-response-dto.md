---
title: "CancelScheduledDmResponseDto"
description: "Wire type CancelScheduledDmResponseDto: Response confirming cancellation of a pending scheduled 1:1 DM message."
kind: schema
status: stable
since: "release 0.1.6"
source: generated
---

`CancelScheduledDmResponseDto` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate. Response confirming cancellation of a pending scheduled 1:1 DM message.

**Status:** stable · **Since:** release 0.1.6 or later

## Fields

As returned by the server. A `null`-able field is still always present.

- `cancelled` (boolean, always present)
- `dm_id` (string, always present)
- `scheduled_id` (string, always present)

## Used by

- Response of [`DELETE /v1/dms/{dm_id}/scheduled/{evt_id}`](/api/groups/cancel-scheduled-dm-message/)
- Response of [`POST /v1/dms/{dm_id}/scheduled/{evt_id}/cancel`](/api/groups/cancel-scheduled-dm-message-via-post/)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/CancelScheduledDmResponseDto`
- [REST API overview](/api/)
