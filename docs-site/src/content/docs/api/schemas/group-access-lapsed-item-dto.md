---
title: "GroupAccessLapsedItemDto"
description: "Wire type GroupAccessLapsedItemDto: One group member who no longer holds the group's current admission key (`GET /v1/groups/{id}/access/lapsed`)."
kind: schema
status: stable
since: "release 0.1.6"
source: generated
---

`GroupAccessLapsedItemDto` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate. One group member who no longer holds the group's current admission key (`GET /v1/groups/{id}/access/lapsed`).

**Status:** stable · **Since:** release 0.1.6 or later

## Fields

As returned by the server. A `null`-able field is still always present.

- `agent_id` (string, always present)
- `reason` (string, always present) — Live computed reason: `"not_member"`, `"badge_not_held"`, `"badge_retired"`, or `"not_staff"`.
- `username` (string or null, may be omitted)

## Used by

- Field of [`GroupAccessLapsedPageDto`](/api/schemas/group-access-lapsed-page-dto/) (response)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/GroupAccessLapsedItemDto`
- [REST API overview](/api/)
