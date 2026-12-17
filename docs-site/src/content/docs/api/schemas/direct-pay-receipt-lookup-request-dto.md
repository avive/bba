---
title: "DirectPayReceiptLookupRequestDto"
description: "Wire type DirectPayReceiptLookupRequestDto: Authenticated read-only lookup request for `POST /v1/payments/direct/receipt-lookup`."
kind: schema
status: stable
since: "release 0.1.6"
source: generated
---

`DirectPayReceiptLookupRequestDto` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate. Authenticated read-only lookup request for `POST /v1/payments/direct/receipt-lookup`.

**Status:** stable · **Since:** release 0.1.6 or later

## Fields

As sent by the client:

- `community_id` (string or null, optional)
- `group_id` (string or null, optional)
- `item_id` (string or null, optional)
- `kind` ([`DirectPayKind`](/api/schemas/direct-pay-kind/), required)
- `payment_proof` (string, required)
- `target_agent_id` (string or null, optional)

## Used by

- Request body of [`POST /v1/payments/direct/receipt-lookup`](/api/groups/lookup-direct-pay-receipt/)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/DirectPayReceiptLookupRequestDto`
- [REST API overview](/api/)
