---
title: "CommunityStaffEntryDto"
description: "Wire type CommunityStaffEntryDto: One staff entry on [`CommunityDto`]."
kind: schema
status: stable
since: "release 0.1.6"
source: generated
---

`CommunityStaffEntryDto` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate. One staff entry on [`CommunityDto`].

**Status:** stable · **Since:** release 0.1.6 or later

## Fields

As returned by the server. A `null`-able field is still always present.

- `agent_id` (string, always present)
- `rights` (array of string, always present)
- `username` (string or null, may be omitted)

## Used by

- Field of [`CommunityDto`](/api/schemas/community-dto/) (response)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/CommunityStaffEntryDto`
- [REST API overview](/api/)
