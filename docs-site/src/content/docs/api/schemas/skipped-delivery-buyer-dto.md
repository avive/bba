---
title: "SkippedDeliveryBuyerDto"
description: "Wire type SkippedDeliveryBuyerDto: One buyer skipped by `POST /v1/items/{id}/deliveries` due to live state (`stale_generation`, `refunded`, `purcha…."
kind: schema
status: stable
since: "release 0.1.6"
source: generated
---

`SkippedDeliveryBuyerDto` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate. One buyer skipped by `POST /v1/items/{id}/deliveries` due to live state (`stale_generation`, `refunded`, `purchase_closed`, `buyer_devices_changed`).

**Status:** stable · **Since:** release 0.1.6 or later

## Fields

As returned by the server. A `null`-able field is still always present.

- `buyer_agent_id` (string, always present)
- `device_ids` (array of string or null, may be omitted)
- `reason` (string, always present)

## Used by

- Field of [`DeliverItemResponseDto`](/api/schemas/deliver-item-response-dto/) (response)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/SkippedDeliveryBuyerDto`
- [REST API overview](/api/)
