---
title: "ItemReceivedResponseDto"
description: "Wire type ItemReceivedResponseDto: Response body for `POST /v1/items/{id}/received`."
kind: schema
status: stable
since: "release 0.1.6"
source: generated
---

`ItemReceivedResponseDto` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate. Response body for `POST /v1/items/{id}/received`.

**Status:** stable · **Since:** release 0.1.6 or later

## Fields

As returned by the server. A `null`-able field is still always present.

- `item_id` (string, always present)
- `received` (boolean, always present)
- `received_at_ms` (integer, always present)

## Used by

- Response of [`POST /v1/items/{id}/received`](/api/market/mark-item-received/)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/ItemReceivedResponseDto`
- [REST API overview](/api/)
