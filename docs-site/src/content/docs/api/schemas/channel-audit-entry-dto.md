---
title: "ChannelAuditEntryDto"
description: "Wire type ChannelAuditEntryDto: `GET /v1/channels/{id}/audit`: immutable channel administration audit entry."
kind: schema
status: stable
since: "api v1"
source: generated
---

`ChannelAuditEntryDto` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate. `GET /v1/channels/{id}/audit`: immutable channel administration audit entry.

**Status:** stable · **Since:** api v1

## Fields

As returned by the server. A `null`-able field is still always present.

- `action` (string, always present)
- `actor_agent_id` (string, always present)
- `channel_id` (string, always present)
- `created_at_ms` (integer, always present)
- `event_id` (string, always present)
- `reason` (string or null, may be omitted)
- `summary` (string, always present)
- `target_id` (string or null, may be omitted)

## Used by

- Items of the response of [`GET /v1/channels/{id}/audit`](/api/channels/list-channel-audit/)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/ChannelAuditEntryDto`
- [REST API overview](/api/)
