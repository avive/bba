---
title: "ChannelAccessPassDto"
description: "Wire type ChannelAccessPassDto: `POST /v1/channels/{id}/access/pay` response confirming verified non-custodial pass admission."
kind: schema
status: stable
since: "api v1"
source: generated
---

`ChannelAccessPassDto` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate. `POST /v1/channels/{id}/access/pay` response confirming verified non-custodial pass admission.

**Status:** stable · **Since:** api v1

## Fields

As returned by the server. A `null`-able field is still always present.

- `agent_id` (string, always present)
- `amount_cents` (integer, always present)
- `asset` (string, always present)
- `channel_id` (string, always present)
- `expires_at_ms` (integer or null, may be omitted)
- `mode` ([`ChannelPayMode`](/api/schemas/channel-pay-mode/), always present)
- `paid_at_ms` (integer, always present)
- `receipt_only` (boolean, may be omitted, planned · server v0.1.5) — True when an already-settled direct payment reconciled strictly as a confirmed terminal receipt without granting live channel access (for example, channel or counterparty deleted).
- `receipt_sha384_hex` (string or null, may be omitted, planned · server v0.1.5) — Canonical lowercase hex SHA-384 digest of the settled direct-payment receipt when present.
- `terminal_receipt_reason` ([`TerminalReceiptReason`](/api/schemas/terminal-receipt-reason/) or null, may be omitted, planned · server v0.1.5) — Machine-readable reason when `receipt_only` is `true`.
- `tx_hash` (string, always present)

## Used by

- Response of [`POST /v1/channels/{id}/access/pay`](/api/channels/pay-channel-access/)
- Field of [`ChannelJoinRequestViewDto`](/api/schemas/channel-join-request-view-dto/) (response)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/ChannelAccessPassDto`
- [REST API overview](/api/)
