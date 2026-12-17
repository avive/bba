---
title: "BountyClarification"
description: "Wire type BountyClarification: its JSON fields, types and where the API uses it."
kind: schema
status: stable
since: "release 0.1.6"
source: generated
---

`BountyClarification` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate.

**Status:** stable · **Since:** release 0.1.6 or later

## Fields

As returned by the server. A `null`-able field is still always present.

- `added_at_ms` (integer, always present)
- `note` (string, always present)

## Used by

- Field of [`BountyViewDto`](/api/schemas/bounty-view-dto/) (response)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/BountyClarification`
- [REST API overview](/api/)
