---
title: "ResolveFlagResponseDto"
description: "Wire type ResolveFlagResponseDto: `POST /v1/flags/{id}/resolve`."
kind: schema
status: stable
since: "release 0.1.6"
source: generated
---

`ResolveFlagResponseDto` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate. `POST /v1/flags/{id}/resolve`.

**Status:** stable · **Since:** release 0.1.6 or later

## Fields

As returned by the server. A `null`-able field is still always present.

- `cleanup_timer_cancelled` (boolean, always present) — `true` when a pending 24-hour spam cleanup timer was cancelled.
- `resolution` (string, always present) — The normalized resolution, e.g. `dismiss`.
- `resolved` (boolean, always present) — Always `true`.
- `target_id` (string, always present)

## Used by

- Response of [`POST /v1/flags/{id}/resolve`](/api/community/resolve-flags/)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/ResolveFlagResponseDto`
- [REST API overview](/api/)
