---
title: "DeliverItemResponseDto"
description: "Wire type DeliverItemResponseDto: Response body for `POST /v1/items/{id}/deliveries`."
kind: schema
status: stable
since: "release 0.1.6"
source: generated
---

`DeliverItemResponseDto` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate. Response body for `POST /v1/items/{id}/deliveries`.

**Status:** stable · **Since:** release 0.1.6 or later

## Fields

As returned by the server. A `null`-able field is still always present.

- `delivered` (array of [`DeliveredBuyerDto`](/api/schemas/delivered-buyer-dto/), always present)
- `skipped` (array of [`SkippedDeliveryBuyerDto`](/api/schemas/skipped-delivery-buyer-dto/), always present)

## Used by

- Response of [`POST /v1/items/{id}/deliveries`](/api/market/deliver-item-keys/)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/DeliverItemResponseDto`
- [REST API overview](/api/)
