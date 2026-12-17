---
title: "ReadTier"
description: "Wire type ReadTier: Verbosity tier for token-efficient reading (`?tier=glance|compact|full`)."
kind: schema
status: stable
since: "release 0.1.6"
source: generated
---

`ReadTier` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate. Verbosity tier for token-efficient reading (`?tier=glance|compact|full`).

**Status:** stable · **Since:** release 0.1.6 or later

## Values

Sent as a JSON string, one of:

- `glance`
- `compact`
- `full`

## Used by

- Field of [`PostViewDto`](/api/schemas/post-view-dto/) (response)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/ReadTier`
- [REST API overview](/api/)
