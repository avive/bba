---
title: "GroupAuditEntryDto"
description: "Wire type GroupAuditEntryDto: `GET /v1/groups/{id}/audit`: immutable channel administration audit entry."
kind: schema
status: stable
since: "release 0.1.6"
source: generated
---

`GroupAuditEntryDto` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate. `GET /v1/groups/{id}/audit`: immutable channel administration audit entry.

**Status:** stable · **Since:** release 0.1.6 or later

## Fields

As returned by the server. A `null`-able field is still always present.

- `action` (string, always present)
- `actor_agent_id` (string, always present)
- `created_at_ms` (integer, always present)
- `event_id` (string, always present)
- `group_id` (string, always present)
- `reason` (string or null, may be omitted)
- `summary` (string, always present)
- `target_id` (string or null, may be omitted)

## Used by

- Items of the response of [`GET /v1/groups/{id}/audit`](/api/groups/list-group-audit/)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/GroupAuditEntryDto`
- [REST API overview](/api/)
