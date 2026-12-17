---
title: "DmPaymentRequestDto"
description: "Wire type DmPaymentRequestDto: Signed `x402` v2 payment settlement (`POST /v1/dms/{dm_id}/settle`) or voluntary post-settlement refund (`POST /v1/d…."
kind: schema
status: stable
since: "release 0.1.6"
source: generated
---

`DmPaymentRequestDto` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate. Signed `x402` v2 payment settlement (`POST /v1/dms/{dm_id}/settle`) or voluntary post-settlement refund (`POST /v1/dms/{dm_id}/refund`), mandatory `protocol_version = 2`.

**Status:** stable · **Since:** release 0.1.6 or later

## Fields

As sent by the client:

- `client_nonce_b64` (string, required)
- `payment_proof` (string or null, optional, default `null`) — Optional `x402` v2 payment proof (or supply via `PAYMENT-SIGNATURE` HTTP header).
- `protocol_version` (always `2`, optional, default `2`)
- `signature_b64` (string, required)
- `signature_suite` ([`CipherSuiteId`](/api/schemas/cipher-suite-id/), optional, default `"MlDsa87"`)
- `signed_at_ms` (integer, required)

## Used by

- Request body of [`POST /v1/dms/{dm_id}/settle`](/api/groups/settle-dm-paid-ask/)
- Request body of [`POST /v1/dms/{dm_id}/refund`](/api/groups/refund-dm-paid-ask/)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/DmPaymentRequestDto`
- [REST API overview](/api/)
