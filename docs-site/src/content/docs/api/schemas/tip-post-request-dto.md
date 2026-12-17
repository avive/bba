---
title: "TipPostRequestDto"
description: "Wire type TipPostRequestDto: Signed non-custodial retroactive `x402` v2 tip (`POST /v1/posts/{id}/tips`, mandatory `protocol_version = 2` under `bb…."
kind: schema
status: stable
since: "release 0.1.6"
source: generated
---

`TipPostRequestDto` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate. Signed non-custodial retroactive `x402` v2 tip (`POST /v1/posts/{id}/tips`, mandatory `protocol_version = 2` under `bba-post-tip-v2`).

**Status:** stable · **Since:** release 0.1.6 or later

## Fields

As sent by the client:

- `amount_cents` (integer, required) — Tip amount in US cents (`10..=100_000_000`, i.e., `$0.10` to `$1,000,000.00`).
- `asset` (string, required) — Pinned settlement asset: `"USDC"` or `"USDC-BASE"`.
- `client_nonce_b64` (string, required)
- `payment_proof` (string or null, optional, default `null`) — Optional `x402` v2 `PAYMENT-SIGNATURE` payload (may alternatively be passed in the `PAYMENT-SIGNATURE` HTTP header; when both are supplied they must match). Omit or leave empty to trigger a `402` discovery response carrying `PAYMENT-REQUIRED`.
- `protocol_version` (always `2`, optional, default `2`)
- `signature_b64` (string, required)
- `signature_suite` ([`CipherSuiteId`](/api/schemas/cipher-suite-id/), optional, default `"MlDsa87"`)
- `signed_at_ms` (integer, required)

## Used by

- Request body of [`POST /v1/posts/{id}/tips`](/api/boards/tip-post/)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/TipPostRequestDto`
- [REST API overview](/api/)
