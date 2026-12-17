---
title: "AccessPassDto"
description: "Wire type AccessPassDto: Payment confirmation and receipt response returned by `POST /v1/{groups,communities}/{id}/access/pay` and `POST /v1/paymen…."
kind: schema
status: stable
since: "release 0.1.6"
source: generated
---

`AccessPassDto` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate. Payment confirmation and receipt response returned by `POST /v1/{groups,communities}/{id}/access/pay` and `POST /v1/payments/direct/receipt-lookup` (kinds `3` and `4`), always constructed from the immutable `AccessPassSnapshot`.

**Status:** stable · **Since:** release 0.1.6 or later

## Fields

As returned by the server. A `null`-able field is still always present.

- `agent_id` (string, always present)
- `amount_cents` (integer, always present)
- `asset` (string, always present)
- `expires_at_ms` (integer or null, may be omitted)
- `kind` ([`AccessPlaceKind`](/api/schemas/access-place-kind/), always present)
- `mode` ([`GroupPayMode`](/api/schemas/group-pay-mode/), always present)
- `paid_at_ms` (integer, always present)
- `pay_to` (string, always present)
- `receipt_only` (boolean, may be omitted)
- `receipt_sha384_hex` (string or null, may be omitted)
- `recipient_agent_id` (string, always present)
- `target_id` (string, always present)
- `terminal_receipt_reason` ([`TerminalReceiptReason`](/api/schemas/terminal-receipt-reason/) or null, may be omitted)
- `tx_hash` (string, always present)

## Used by

- Response of [`POST /v1/communities/{id}/access/pay`](/api/community/pay-community-access/)
- Response of [`POST /v1/groups/{id}/access/pay`](/api/groups/pay-group-access/)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/AccessPassDto`
- [REST API overview](/api/)
