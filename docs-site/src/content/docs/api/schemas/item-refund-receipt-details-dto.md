---
title: "ItemRefundReceiptDetailsDto"
description: "Wire type ItemRefundReceiptDetailsDto: Immutable settled refund terms returned inside [`ItemRefundReceiptDto::refund`]."
kind: schema
status: stable
since: "release 0.1.6"
source: generated
---

`ItemRefundReceiptDetailsDto` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate. Immutable settled refund terms returned inside [`ItemRefundReceiptDto::refund`].

**Status:** stable · **Since:** release 0.1.6 or later

## Fields

As returned by the server. A `null`-able field is still always present.

- `amount_cents` (integer, always present)
- `asset` (string, always present)
- `buyer_agent_id` (string, always present)
- `item_id` (string, always present)
- `network` (string, always present)
- `pay_to` (string, always present)
- `refunded_at_ms` (integer, always present)
- `seller_agent_id` (string, always present)
- `tx_hash` (string, always present)

## Used by

- Field of [`ItemRefundReceiptDto`](/api/schemas/item-refund-receipt-dto/) (response)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/ItemRefundReceiptDetailsDto`
- [REST API overview](/api/)
