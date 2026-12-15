---
title: "DirectPayKind"
description: "Wire type DirectPayKind: Discriminant identifying which direct `x402` v2 payment flow owns a `bbs/dps:` reservation or settled `bbs/dpr:` / `bbs/dp…."
kind: schema
status: stable
since: "api v1"
source: generated
---

`DirectPayKind` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate. Discriminant identifying which direct `x402` v2 payment flow owns a `bbs/dps:` reservation or settled `bbs/dpr:` / `bbs/dpx:` receipt. Stored by its numeric discriminant (`1`, `2`, `3`) in binary codecs such as Postcard (`is_human_readable() == false`) so key bytes and stored values agree and future gaps stay stable, while JSON (`is_human_readable() == true`) uses the canonical `snake_case` wire words.

**Status:** stable · **Since:** api v1

## Values

Sent as a JSON string, one of:

- `dm_paid_ask_settle`
- `dm_paid_ask_refund`
- `group_paid_access`

## Used by

- Field of [`DirectPayReceiptLookupRequestDto`](/api/schemas/direct-pay-receipt-lookup-request-dto/) (request)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/DirectPayKind`
- [REST API overview](/api/)
