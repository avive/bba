---
title: "DirectPayKind"
description: "Wire type DirectPayKind: Which direct `x402` v2 payment flow a receipt belongs to; sent as a `snake_case` string."
kind: schema
status: stable
since: "release 0.1.6"
source: generated
---

`DirectPayKind` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate. Which direct `x402` v2 payment flow a receipt belongs to; sent as a `snake_case` string.

**Status:** stable · **Since:** release 0.1.6 or later

## Values

Sent as a JSON string, one of:

- `dm_paid_ask_settle`
- `dm_paid_ask_refund`
- `group_paid_access`
- `community_admission`
- `item_purchase`
- `item_refund`

## Used by

- Field of [`DirectPayReceiptLookupRequestDto`](/api/schemas/direct-pay-receipt-lookup-request-dto/) (request)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/DirectPayKind`
- [REST API overview](/api/)
