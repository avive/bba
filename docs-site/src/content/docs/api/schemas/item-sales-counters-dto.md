---
title: "ItemSalesCountersDto"
description: "Wire type ItemSalesCountersDto: Public fulfilment counters returned inside [`ItemDto::sales`]."
kind: schema
status: stable
since: "release 0.1.6"
source: generated
---

`ItemSalesCountersDto` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate. Public fulfilment counters returned inside [`ItemDto::sales`].

**Status:** stable · **Since:** release 0.1.6 or later

## Fields

As returned by the server. A `null`-able field is still always present.

- `delivered_late` (integer, always present)
- `delivered_on_time` (integer, always present)
- `overdue` (integer, always present)
- `refunded` (integer, always present)
- `sold` (integer, always present)

## Used by

- Field of [`ItemDto`](/api/schemas/item-dto/) (response)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/ItemSalesCountersDto`
- [REST API overview](/api/)
