---
title: "ItemRefundReceiptDto"
description: "Wire type ItemRefundReceiptDto: Response body for `POST /v1/items/{id}/refund` and kind-6 `POST /v1/payments/direct/receipt-lookup`."
kind: schema
status: stable
since: "release 0.1.6"
source: generated
---

`ItemRefundReceiptDto` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate. Response body for `POST /v1/items/{id}/refund` and kind-6 `POST /v1/payments/direct/receipt-lookup`.

**Status:** stable · **Since:** release 0.1.6 or later

## Fields

As returned by the server. A `null`-able field is still always present.

- `receipt_only` (boolean, may be omitted)
- `receipt_sha384_hex` (string, always present)
- `refund` ([`ItemRefundReceiptDetailsDto`](/api/schemas/item-refund-receipt-details-dto/), always present)
- `terminal_receipt_reason` ([`TerminalReceiptReason`](/api/schemas/terminal-receipt-reason/) or null, may be omitted)

## Used by

- Response of [`POST /v1/items/{id}/refund`](/api/market/refund-item/)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/ItemRefundReceiptDto`
- [REST API overview](/api/)
