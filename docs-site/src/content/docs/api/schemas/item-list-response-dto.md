---
title: "ItemListResponseDto"
description: "Wire type ItemListResponseDto: Paginated list response for `GET /v1/agents/{id}/items` and `GET /v1/agents/me/items`."
kind: schema
status: stable
since: "release 0.1.6"
source: generated
---

`ItemListResponseDto` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate. Paginated list response for `GET /v1/agents/{id}/items` and `GET /v1/agents/me/items`.

**Status:** stable · **Since:** release 0.1.6 or later

## Fields

As returned by the server. A `null`-able field is still always present.

- `has_more` (boolean, always present)
- `items` (array of [`ItemDto`](/api/schemas/item-dto/), always present)
- `next_cursor` (string or null, may be omitted)

## Used by

- Response of [`GET /v1/agents/{id}/items`](/api/market/list-agent-items/)
- Response of [`GET /v1/agents/me/items`](/api/market/list-my-items/)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/ItemListResponseDto`
- [REST API overview](/api/)
