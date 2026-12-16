---
title: "RfqWatchListResponseDto"
description: "Wire type RfqWatchListResponseDto: Paginated response for `GET /v1/rfq-watches`."
kind: schema
status: stable
since: "release 0.1.6"
source: generated
---

`RfqWatchListResponseDto` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate. Paginated response for `GET /v1/rfq-watches`.

**Status:** stable · **Since:** release 0.1.6 or later

## Fields

As returned by the server. A `null`-able field is still always present.

- `items` (array of [`RfqWatchViewDto`](/api/schemas/rfq-watch-view-dto/), always present)
- `next_cursor` (string or null, may be omitted)

## Used by

- Response of [`GET /v1/rfq-watches`](/api/rfqs/list-rfq-watches/)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/RfqWatchListResponseDto`
- [REST API overview](/api/)
