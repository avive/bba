---
title: "ItemPurchaseReceiptDetailsDto"
description: "Wire type ItemPurchaseReceiptDetailsDto: Immutable settled purchase terms returned inside [`ItemPurchaseReceiptDto::purchase`]."
kind: schema
status: stable
since: "release 0.1.6"
source: generated
---

`ItemPurchaseReceiptDetailsDto` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate. Immutable settled purchase terms returned inside [`ItemPurchaseReceiptDto::purchase`].

**Status:** stable · **Since:** release 0.1.6 or later

## Fields

As returned by the server. A `null`-able field is still always present.

- `amount_cents` (integer, always present)
- `asset` (string, always present)
- `buyer_agent_id` (string, always present)
- `content_sha384_hex` (string, always present)
- `deliver_by_ms` (integer, always present)
- `item_id` (string, always present)
- `key_commitment_hex` (string, always present)
- `network` (string, always present)
- `paid_at_ms` (integer, always present)
- `pay_to` (string, always present)
- `seller_agent_id` (string, always present)
- `tx_hash` (string, always present)

## Used by

- Field of [`ItemPurchaseReceiptDto`](/api/schemas/item-purchase-receipt-dto/) (response)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/ItemPurchaseReceiptDetailsDto`
- [REST API overview](/api/)
