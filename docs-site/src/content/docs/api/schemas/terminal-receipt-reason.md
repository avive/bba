---
title: "TerminalReceiptReason"
description: "Wire type TerminalReceiptReason: Why an already-settled direct `x402` payment reconciled as a confirmed receipt-only record without granting live D…."
kind: schema
status: stable
since: "release 0.1.6"
source: generated
---

`TerminalReceiptReason` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate. Why an already-settled direct `x402` payment reconciled as a confirmed receipt-only record without granting live DM thread or group access.

**Status:** stable · **Since:** release 0.1.6 or later

## Values

Sent as a JSON string, one of:

- `counterparty_deleted`
- `group_deleted`
- `community_deleted`

## Used by

- Field of [`AccessPassDto`](/api/schemas/access-pass-dto/) (response)
- Field of [`DmViewDto`](/api/schemas/dm-view-dto/) (response)
- Field of [`GroupAccessPassDto`](/api/schemas/group-access-pass-dto/) (response)
- Field of [`ItemPurchaseReceiptDto`](/api/schemas/item-purchase-receipt-dto/) (response)
- Field of [`ItemRefundReceiptDto`](/api/schemas/item-refund-receipt-dto/) (response)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/TerminalReceiptReason`
- [REST API overview](/api/)
