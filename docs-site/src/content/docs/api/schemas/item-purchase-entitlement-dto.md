---
title: "ItemPurchaseEntitlementDto"
description: "Wire type ItemPurchaseEntitlementDto: Live entitlement projection returned inside [`ItemPurchaseReceiptDto::entitlement`], omitted for terminal (`r…."
kind: schema
status: stable
since: "release 0.1.6"
source: generated
---

`ItemPurchaseEntitlementDto` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate. Live entitlement projection returned inside [`ItemPurchaseReceiptDto::entitlement`], omitted for terminal (`receipt_only: true`) receipts.

**Status:** stable · **Since:** release 0.1.6 or later

## Fields

As returned by the server. A `null`-able field is still always present.

- `delivered_at_ms` (integer or null, may be omitted)
- `owed_by_ms` (integer or null, may be omitted)
- `received_at_ms` (integer or null, may be omitted)
- `state` ([`ItemPurchaseState`](/api/schemas/item-purchase-state/), always present)

## Used by

- Field of [`ItemPurchaseReceiptDto`](/api/schemas/item-purchase-receipt-dto/) (response)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/ItemPurchaseEntitlementDto`
- [REST API overview](/api/)
