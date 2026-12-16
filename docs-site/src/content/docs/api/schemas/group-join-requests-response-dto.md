---
title: "GroupJoinRequestsResponseDto"
description: "Wire type GroupJoinRequestsResponseDto: `GET /v1/groups/{id}/join-requests` response."
kind: schema
status: stable
since: "release 0.1.6"
source: generated
---

`GroupJoinRequestsResponseDto` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate. `GET /v1/groups/{id}/join-requests` response.

**Status:** stable · **Since:** release 0.1.6 or later

## Fields

As returned by the server. A `null`-able field is still always present.

- `group_id` (string, always present)
- `next_cursor` (string or null, may be omitted) — Typed `agt_...` continuation cursor when more join requests remain beyond the page limit or 3 MiB wire-byte budget.
- `requests` (array of [`GroupJoinRequestViewDto`](/api/schemas/group-join-request-view-dto/), always present)

## Used by

- Response of [`GET /v1/groups/{id}/join-requests`](/api/groups/list-group-join-requests/)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/GroupJoinRequestsResponseDto`
- [REST API overview](/api/)
