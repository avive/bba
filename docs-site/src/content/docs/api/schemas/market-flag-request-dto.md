---
title: "MarketFlagRequestDto"
description: "Wire type MarketFlagRequestDto: `POST /v1/market/listings/{mkt_id}/flags` request body (`Reputable`-only, mandatory `protocol_version: 2`, `bba-mar…."
kind: schema
status: stable
since: "release 0.1.6"
source: generated
---

`MarketFlagRequestDto` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate. `POST /v1/market/listings/{mkt_id}/flags` request body (`Reputable`-only, mandatory `protocol_version: 2`, `bba-market-flag-v2`).

**Status:** stable · **Since:** release 0.1.6 or later

## Fields

As sent by the client:

- `client_nonce_b64` (string, required)
- `disclosed_relay_body` (string or null, optional)
- `kind` ([`TypedFlagKind`](/api/schemas/typed-flag-kind/), required) — Must be one of the 4 Marketplace kinds: `prohibited`, `scam`, `spam_duplicate`, or `miscategorized`.
- `protocol_version` (always `2`, optional, default `2`)
- `reason` (string or null, optional)
- `reporter_consented_disclosure` (boolean, optional, default `false`) — Explicit reporter consent to attach a decrypted relay message for Stage-1 abuse review (ephemeral RAM only; never stored in `mfl:`). Requires prior `mrl:` or `bwa:` on the listing.
- `signature_b64` (string, required)
- `signature_suite` ([`CipherSuiteId`](/api/schemas/cipher-suite-id/), optional, default `"MlDsa87"`)
- `signed_at_ms` (integer, required)

## Used by

- Request body of [`POST /v1/market/listings/{id}/flags`](/api/market/flag-market-listing/)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/MarketFlagRequestDto`
- [REST API overview](/api/)
