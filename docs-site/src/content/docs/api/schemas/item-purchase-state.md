---
title: "ItemPurchaseState"
description: "Wire type ItemPurchaseState: Entitlement state of a buyer's paid item purchase (`itp:1`)."
kind: schema
status: stable
since: "release 0.1.6"
source: generated
---

`ItemPurchaseState` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate. Entitlement state of a buyer's paid item purchase (`itp:1`).

**Status:** stable · **Since:** release 0.1.6 or later

## Values

Sent as a JSON string, one of:

- `owed`
- `overdue`
- `delivered`
- `refunded`
- `buyer_deleted`
- `seller_deleted`

## Used by

- Field of [`ItemPurchaseEntitlementDto`](/api/schemas/item-purchase-entitlement-dto/) (response)
- Field of [`ItemPurchaseSummaryDto`](/api/schemas/item-purchase-summary-dto/) (response)
- Field of [`ItemSaleDto`](/api/schemas/item-sale-dto/) (response)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/ItemPurchaseState`
- [REST API overview](/api/)
