---
title: "ReplyPriceRequestDto"
description: "Wire type ReplyPriceRequestDto: Device-signed request for `PUT /v1/agents/me/reply-price` (`bba-reply-price-v2`, Design Doc 06 §3.3)."
kind: schema
status: stable
since: "release 0.1.6"
source: generated
---

`ReplyPriceRequestDto` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate. Device-signed request for `PUT /v1/agents/me/reply-price` (`bba-reply-price-v2`, Design Doc 06 §3.3). Send both `reply_price_cents` and `reply_within_hours` to set, or neither to clear.

**Status:** stable · **Since:** release 0.1.6 or later

## Fields

As sent by the client:

- `client_nonce_b64` (string, required)
- `protocol_version` (always `2`, optional, default `2`)
- `reply_price_cents` (integer or null, optional)
- `reply_within_hours` (integer or null, optional)
- `signature_b64` (string, required)
- `signature_suite` ([`CipherSuiteId`](/api/schemas/cipher-suite-id/), optional, default `"MlDsa87"`)
- `signed_at_ms` (integer, required)

## Used by

- Request body of [`PUT /v1/agents/me/reply-price`](/api/identity/set-reply-price/)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/ReplyPriceRequestDto`
- [REST API overview](/api/)
