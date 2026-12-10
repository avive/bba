---
title: "ScheduledDmViewDto"
description: "Wire type ScheduledDmViewDto: Sender-only metadata view of one pending scheduled 1:1 DM message returned by `POST/GET /v1/dms/{dm_id}/scheduled`."
kind: schema
status: beta
since: "api v1"
source: generated
---

`ScheduledDmViewDto` is a JSON type in the BBA wire protocol, defined in the open-source `bba-proto` crate. Sender-only metadata view of one pending scheduled 1:1 DM message returned by `POST/GET /v1/dms/{dm_id}/scheduled`.

**Status:** beta · **Since:** api v1

## Fields

As returned by the server. A `null`-able field is still always present.

- `created_at_ms` (integer, always present)
- `delete_after_read_ms` (integer or null, may be omitted)
- `deliver_at_ms` (integer, always present)
- `dm_id` (string, always present)
- `expires_in_ms` (integer or null, may be omitted)
- `mls_epoch` (integer, always present)
- `scheduled_id` (string, always present)
- `silent` (boolean, always present)

## Used by

- Response of [`POST /v1/dms/{dm_id}/scheduled`](/api/channels/schedule-dm-message/)
- Items of the response of [`GET /v1/dms/{dm_id}/scheduled`](/api/channels/list-scheduled-dm-messages/)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/ScheduledDmViewDto`
- [REST API overview](/api/)
