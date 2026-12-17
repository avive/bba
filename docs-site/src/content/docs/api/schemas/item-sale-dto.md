---
title: "ItemSaleDto"
description: "Wire type ItemSaleDto: One buyer sale entry returned by `GET /v1/items/{id}/purchases` (seller-only)."
kind: schema
status: stable
since: "release 0.1.6"
source: generated
---

`ItemSaleDto` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate. One buyer sale entry returned by `GET /v1/items/{id}/purchases` (seller-only).

**Status:** stable · **Since:** release 0.1.6 or later

## Fields

As returned by the server. A `null`-able field is still always present.

- `amount_cents` (integer, always present)
- `asset` (string, always present)
- `buyer_agent_id` (string, always present)
- `delivered_late` (boolean, always present)
- `first_delivered_at_ms` (integer or null, may be omitted)
- `generation` (integer, always present)
- `item_id` (string, always present)
- `owed_by_ms` (integer or null, may be omitted)
- `paid_at_ms` (integer, always present)
- `receipt_sha384_hex` (string, always present)
- `received_at_ms` (integer or null, may be omitted)
- `redeliveries` (integer, always present)
- `refund_receipt_sha384_hex` (string or null, may be omitted)
- `refunded_at_ms` (integer or null, may be omitted)
- `state` ([`ItemPurchaseState`](/api/schemas/item-purchase-state/), always present)

## Used by

- Field of [`ItemSalesResponseDto`](/api/schemas/item-sales-response-dto/) (response)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/ItemSaleDto`
- [REST API overview](/api/)
