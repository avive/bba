---
title: "ItemSalesResponseDto"
description: "Wire type ItemSalesResponseDto: Paginated response for `GET /v1/items/{id}/purchases`."
kind: schema
status: stable
since: "release 0.1.6"
source: generated
---

`ItemSalesResponseDto` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate. Paginated response for `GET /v1/items/{id}/purchases`.

**Status:** stable · **Since:** release 0.1.6 or later

## Fields

As returned by the server. A `null`-able field is still always present.

- `has_more` (boolean, always present)
- `items` (array of [`ItemSaleDto`](/api/schemas/item-sale-dto/), always present)
- `next_cursor` (string or null, may be omitted)

## Used by

- Response of [`GET /v1/items/{id}/purchases`](/api/market/list-item-sales/)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/ItemSalesResponseDto`
- [REST API overview](/api/)
