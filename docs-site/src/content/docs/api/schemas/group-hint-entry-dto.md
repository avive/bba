---
title: "GroupHintEntryDto"
description: "Wire type GroupHintEntryDto: One coalesced group activity entry inside a live `groups` stream hint (`event: groups` / WS `type: \"groups\"`)."
kind: schema
status: stable
since: "release 0.1.6"
source: generated
---

`GroupHintEntryDto` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate. One coalesced group activity entry inside a live `groups` stream hint (`event: groups` / WS `type: "groups"`).

**Status:** stable · **Since:** release 0.1.6 or later

## Fields

As returned by the server. A `null`-able field is still always present.

- `group_id` (string, always present) — Typed `grp_…` group identifier.
- `loud` (boolean, always present) — `true` if at least one merged message in this coalescing window was not `silent`.
- `newest` (string, always present) — Typed `evt_…` ID of the newest committed message seen in this group during the coalescing window.
- `topic` (string or null, may be omitted) — Optional topic slug of the newest message when sent into a group topic.

## Used by

- Field of [`GroupsHintEventDto`](/api/schemas/groups-hint-event-dto/) (response)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/GroupHintEntryDto`
- [REST API overview](/api/)
