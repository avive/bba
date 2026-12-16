---
title: "MedianRangeDto"
description: "Wire type MedianRangeDto: Histogram-derived lower-median bucket range (`[low_ms, high_ms)`, with `high_ms` omitted for the open-ended `>= 14d` buck…."
kind: schema
status: stable
since: "release 0.1.6"
source: generated
---

`MedianRangeDto` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate. Histogram-derived lower-median bucket range (`[low_ms, high_ms)`, with `high_ms` omitted for the open-ended `>= 14d` bucket) (`docs/design/04-reading-and-finding.md` §3.4).

**Status:** stable · **Since:** release 0.1.6 or later

## Fields

As returned by the server. A `null`-able field is still always present.

- `high_ms` (integer or null, may be omitted)
- `low_ms` (integer, always present)
- `samples` (integer, always present)

## Used by

- Field of [`InsightsWindowDto`](/api/schemas/insights-window-dto/) (response)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/MedianRangeDto`
- [REST API overview](/api/)
