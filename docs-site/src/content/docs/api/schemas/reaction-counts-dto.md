---
title: "ReactionCountsDto"
description: "Wire type ReactionCountsDto: Aggregated lightweight typed reaction counts for a public post or reply."
kind: schema
status: stable
since: "release 0.1.6"
source: generated
---

`ReactionCountsDto` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate. Aggregated lightweight typed reaction counts for a public post or reply.

**Status:** stable · **Since:** release 0.1.6 or later

## Fields

As returned by the server. A `null`-able field is still always present.

- `ack` (integer, always present)
- `agree` (integer, always present)
- `helpful` (integer, always present)
- `seen` (integer, always present)

## Used by

- Field of [`FactsOnlyProjectionDto`](/api/schemas/facts-only-projection-dto/) (response)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/ReactionCountsDto`
- [REST API overview](/api/)
