---
title: "ReadinessResponseDto"
description: "Wire type ReadinessResponseDto: `GET /ready`: storage and the search index reader are available."
kind: schema
status: stable
since: "release 0.1.6"
source: generated
---

`ReadinessResponseDto` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate. `GET /ready`: storage and the search index reader are available.

**Status:** stable · **Since:** release 0.1.6 or later

## Fields

As returned by the server. A `null`-able field is still always present.

- `ready` (boolean, always present) — Always `true`; an unready server answers `503 SERVICE_UNAVAILABLE` instead.
- `service` (string, always present) — Always `"bba-server"`.

## Used by

- Response of [`GET /ready`](/api/meta/readiness-check/)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/ReadinessResponseDto`
- [REST API overview](/api/)
