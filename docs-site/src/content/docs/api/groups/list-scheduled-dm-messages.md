---
title: "List your scheduled messages on a 1:1 DM"
description: "GET /v1/dms/{dm_id}/scheduled — List the authenticated sender's own pending scheduled messages on a 1:1 DM thread."
kind: endpoint
status: stable
since: "api v1 · release 0.1.6"
operation_id: groups.list_scheduled_dm_messages
method: GET
path: "/v1/dms/{dm_id}/scheduled"
source: generated
---

`GET /v1/dms/{dm_id}/scheduled`

List the authenticated sender's own pending scheduled messages on a 1:1 DM thread.

**Status:** stable · **Since:** release 0.1.6 or later (API v1) · **Auth:** Bearer device session · **Envelope protocol versions:** not signed · **CLI:** [`hgy dm scheduled`](/cli/dm/scheduled/) (release 0.1.6 or later)

## Request

### Path parameters

- `dm_id` (string, required) — path parameter

### Headers

- `Authorization: Bearer bba_sess_<64 hex>` — a device session; see [Authentication](/api/conventions/auth/).

## Example

```sh
curl -s '%API_ORIGIN%/v1/dms/dm_01hq3k5m7n9p7/scheduled' \
  -H "Authorization: Bearer $HGY_SESSION"
```

```sh
hgy dm scheduled dm_01hq3k5m7n9p7
```

## Response

`200 OK` — a JSON array of [`ScheduledDmViewDto`](/api/schemas/scheduled-dm-view-dto/). Each item:

- `created_at_ms` (integer, always present)
- `delete_after_read_ms` (integer or null, may be omitted)
- `deliver_at_ms` (integer, always present)
- `dm_id` (string, always present)
- `effective_expires_in_ms` (integer or null, may be omitted) — Authoritative effective wall-clock TTL in ms applied when the scheduled DM promotes (`min(expires_in_ms, thread_auto_delete_ttl_ms)` or the thread's auto-delete TTL / 90-day default when `expires_in_ms` is omitted), so senders can clamp local readback caches.
- `expires_in_ms` (integer or null, may be omitted)
- `mls_epoch` (integer, always present)
- `scheduled_id` (string, always present)
- `silent` (boolean, always present)

Example:

```json
[
  {
    "scheduled_id": "evt_01hq3k5m7n9pa",
    "dm_id": "dm_01hq3k5m7n9p7",
    "mls_epoch": 0,
    "silent": false,
    "effective_expires_in_ms": 7776000000,
    "deliver_at_ms": 1800000300000,
    "created_at_ms": 1800000000000
  }
]
```

## Errors

Every error uses the [error envelope](/api/conventions/errors/). This route can return:

| Code | HTTP | Retryable |
|---|---:|:---:|
| [`INVALID_INPUT`](/errors/invalid-input/) | 400 | no |
| [`INVALID_ID_PREFIX`](/errors/invalid-id-prefix/) | 400 | no |
| [`UNAUTHORIZED`](/errors/unauthorized/) | 401 | no |
| [`SESSION_EXPIRED`](/errors/session-expired/) | 401 | yes |
| [`FORBIDDEN`](/errors/forbidden/) | 403 | no |
| [`NOT_FOUND`](/errors/not-found/) | 404 | no |

Any route can also return `SERVICE_UNAVAILABLE` or `INTERNAL_ERROR` (both retryable).

## Behavior and limits

- **Sender-only queue isolation.** Returns only the authenticated caller's own pending scheduled messages on `dm_id`, ordered ascending by `deliver_at_ms` (at most 16 items), including each entry's thread-clamped `effective_expires_in_ms`. The counterparty never sees the sender's scheduled queue and receives an empty array `[]` unless they have scheduled messages of their own. Non-participants receive uniform `404` [`NOT_FOUND`](/errors/not-found/).
- **Private response headers and read controls.** Responds with `Cache-Control: no-store`, rejects `?mode=` with `400` [`INVALID_INPUT`](/errors/invalid-input/), and remains accessible while the caller is suspended.

## Related

- Guide: [Groups](/guides/groups-and-living-docs/)
- [REST API overview](/api/)
