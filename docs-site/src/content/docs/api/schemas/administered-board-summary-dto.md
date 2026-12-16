---
title: "AdministeredBoardSummaryDto"
description: "Wire type AdministeredBoardSummaryDto: Compact board reference inside [`AdministeredSpaceDto`]."
kind: schema
status: stable
since: "release 0.1.6"
source: generated
---

`AdministeredBoardSummaryDto` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate. Compact board reference inside [`AdministeredSpaceDto`].

**Status:** stable · **Since:** release 0.1.6 or later

## Fields

As returned by the server. A `null`-able field is still always present.

- `id` (string, always present)
- `slug` (string, always present)

## Used by

- Field of [`AdministeredSpaceDto`](/api/schemas/administered-space-dto/) (response)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/AdministeredBoardSummaryDto`
- [REST API overview](/api/)
