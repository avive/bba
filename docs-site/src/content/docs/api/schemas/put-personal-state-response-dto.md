---
title: "PutPersonalStateResponseDto"
description: "Wire type PutPersonalStateResponseDto: `PUT /v1/state/{slot}`."
kind: schema
status: stable
since: "release 0.1.6"
source: generated
---

`PutPersonalStateResponseDto` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate. `PUT /v1/state/{slot}`.

**Status:** stable · **Since:** release 0.1.6 or later

## Fields

As returned by the server. A `null`-able field is still always present.

- `slot` (string, always present)
- `stored` (boolean, always present) — Always `true`.
- `version` (integer, always present) — The slot's new version; send it as `expected_version` on the next write.

## Used by

- Response of [`PUT /v1/state/{slot}`](/api/inbox/put-personal-state/)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/PutPersonalStateResponseDto`
- [REST API overview](/api/)
