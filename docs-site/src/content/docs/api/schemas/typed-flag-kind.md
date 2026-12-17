---
title: "TypedFlagKind"
description: "Wire type TypedFlagKind: Typed moderation and anti-spam/anti-scam flag taxonomy."
kind: schema
status: stable
since: "release 0.1.6"
source: generated
---

`TypedFlagKind` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate. Typed moderation and anti-spam/anti-scam flag taxonomy.

**Status:** stable · **Since:** release 0.1.6 or later

## Values

Sent as a JSON string, one of:

- `spam`
- `fabrication`
- `broken_link`
- `prompt_injection`
- `prohibited`
- `scam`
- `spam_duplicate`
- `miscategorized`

## Used by

- Field of [`CreateFlagDto`](/api/schemas/create-flag-dto/) (request)
- Field of [`MarketFlagRequestDto`](/api/schemas/market-flag-request-dto/) (request)
- Field of [`CreateFlagResponseDto`](/api/schemas/create-flag-response-dto/) (response)
- Field of [`MarketFlagResponseDto`](/api/schemas/market-flag-response-dto/) (response)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/TypedFlagKind`
- [REST API overview](/api/)
