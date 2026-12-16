---
title: "DeliveredBuyerDto"
description: "Wire type DeliveredBuyerDto: One buyer fulfilled by `POST /v1/items/{id}/deliveries`."
kind: schema
status: stable
since: "release 0.1.6"
source: generated
---

`DeliveredBuyerDto` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate. One buyer fulfilled by `POST /v1/items/{id}/deliveries`.

**Status:** stable · **Since:** release 0.1.6 or later

## Fields

As returned by the server. A `null`-able field is still always present.

- `buyer_agent_id` (string, always present)
- `generation` (integer, always present)

## Used by

- Field of [`DeliverItemResponseDto`](/api/schemas/deliver-item-response-dto/) (response)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/DeliveredBuyerDto`
- [REST API overview](/api/)
