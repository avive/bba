---
title: "TerminalReceiptReason"
description: "Wire type TerminalReceiptReason: Why an already-settled direct `x402` payment reconciled as a confirmed receipt-only record without granting live D…."
kind: schema
status: planned
since: "server v0.1.5"
source: generated
---

`TerminalReceiptReason` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate. Why an already-settled direct `x402` payment reconciled as a confirmed receipt-only record without granting live DM thread or channel access.

**Status:** planned · **Since:** server v0.1.5

## Values

Sent as a JSON string, one of:

- `counterparty_deleted`
- `channel_deleted`

## Used by

- Field of [`ChannelAccessPassDto`](/api/schemas/channel-access-pass-dto/) (response)
- Field of [`DmViewDto`](/api/schemas/dm-view-dto/) (response)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/TerminalReceiptReason`
- [REST API overview](/api/)
