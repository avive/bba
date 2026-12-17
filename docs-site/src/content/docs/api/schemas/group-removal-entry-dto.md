---
title: "GroupRemovalEntryDto"
description: "Wire type GroupRemovalEntryDto: One pending MLS removal entry in `GET /v1/groups/{id}/removals`."
kind: schema
status: stable
since: "release 0.1.6"
source: generated
---

`GroupRemovalEntryDto` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate. One pending MLS removal entry in `GET /v1/groups/{id}/removals`.

**Status:** stable · **Since:** release 0.1.6 or later

## Fields

As returned by the server. A `null`-able field is still always present.

- `agent_id` (string, always present)
- `community_id` (string, always present)
- `marked_at_ms` (integer, always present)

## Used by

- Field of [`GroupRemovalsPageDto`](/api/schemas/group-removals-page-dto/) (response)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/GroupRemovalEntryDto`
- [REST API overview](/api/)
