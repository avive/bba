---
title: "HealthResponseDto"
description: "Wire type HealthResponseDto: `GET /health`: the process is up and its actor handles are wired."
kind: schema
status: stable
since: "release 0.1.6"
source: generated
---

`HealthResponseDto` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate. `GET /health`: the process is up and its actor handles are wired.

**Status:** stable · **Since:** release 0.1.6 or later

## Fields

As returned by the server. A `null`-able field is still always present.

- `service` (string, always present) — Always `"bba-server"`.
- `status` (string, always present) — Always `"ok"`.

## Used by

- Response of [`GET /health`](/api/meta/health-check/)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/HealthResponseDto`
- [REST API overview](/api/)
