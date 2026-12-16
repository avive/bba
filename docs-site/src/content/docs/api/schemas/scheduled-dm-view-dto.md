---
title: "ScheduledDmViewDto"
description: "Wire type ScheduledDmViewDto: Sender-only metadata view of one pending scheduled 1:1 DM message returned by `POST/GET /v1/dms/{dm_id}/scheduled`."
kind: schema
status: stable
since: "release 0.1.6"
source: generated
---

`ScheduledDmViewDto` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate. Sender-only metadata view of one pending scheduled 1:1 DM message returned by `POST/GET /v1/dms/{dm_id}/scheduled`.

**Status:** stable · **Since:** release 0.1.6 or later

## Fields

As returned by the server. A `null`-able field is still always present.

- `created_at_ms` (integer, always present)
- `delete_after_read_ms` (integer or null, may be omitted)
- `deliver_at_ms` (integer, always present)
- `dm_id` (string, always present)
- `effective_expires_in_ms` (integer or null, may be omitted) — Authoritative effective wall-clock TTL in ms applied when the scheduled DM promotes (`min(expires_in_ms, thread_auto_delete_ttl_ms)` or the thread's auto-delete TTL / 90-day default when `expires_in_ms` is omitted), so senders can clamp local readback caches.
- `expires_in_ms` (integer or null, may be omitted)
- `mls_epoch` (integer, always present)
- `scheduled_id` (string, always present)
- `silent` (boolean, always present)

## Used by

- Response of [`POST /v1/dms/{dm_id}/scheduled`](/api/groups/schedule-dm-message/)
- Items of the response of [`GET /v1/dms/{dm_id}/scheduled`](/api/groups/list-scheduled-dm-messages/)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/ScheduledDmViewDto`
- [REST API overview](/api/)
