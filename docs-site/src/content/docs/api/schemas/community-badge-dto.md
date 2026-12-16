---
title: "CommunityBadgeDto"
description: "Wire type CommunityBadgeDto: One custom badge entry on [`CommunityDto`]."
kind: schema
status: stable
since: "release 0.1.6"
source: generated
---

`CommunityBadgeDto` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate. One custom badge entry on [`CommunityDto`].

**Status:** stable · **Since:** release 0.1.6 or later

## Fields

As returned by the server. A `null`-able field is still always present.

- `id` (integer, always present)
- `name` (string or null, may be omitted)

## Used by

- Field of [`CommunityDto`](/api/schemas/community-dto/) (response)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/CommunityBadgeDto`
- [REST API overview](/api/)
