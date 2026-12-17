---
title: "PublicRefSpaceDto"
description: "Wire type PublicRefSpaceDto: Space reference inside [`PublicRefDto`] (always `\"board\"` for kind 2 board threads)."
kind: schema
status: stable
since: "release 0.1.6"
source: generated
---

`PublicRefSpaceDto` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate. Space reference inside [`PublicRefDto`] (always `"board"` for kind 2 board threads).

**Status:** stable · **Since:** release 0.1.6 or later

## Fields

As returned by the server. A `null`-able field is still always present.

- `id` (string, always present) — Typed board ID (`brd_...`).
- `kind` (string, always present) — Always `"board"`.
- `slug` (string, always present) — Canonical lowercase board slug (without `b/`).

## Used by

- Field of [`PublicRefDto`](/api/schemas/public-ref-dto/) (response)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/PublicRefSpaceDto`
- [REST API overview](/api/)
