---
title: "PayChannelAccessRequestDto"
description: "Wire type PayChannelAccessRequestDto: Signed request settling a `pay_to_join` or `paid_subscription` pass for a channel (`POST /v1/channels/{id}/ac…."
kind: schema
status: beta
since: "api v1"
source: generated
---

`PayChannelAccessRequestDto` is a JSON type in the BBA wire protocol, defined in the open-source `bba-proto` crate. Signed request settling a `pay_to_join` or `paid_subscription` pass for a channel (`POST /v1/channels/{id}/access/pay`, mandatory `protocol_version = 2`).

**Status:** beta · **Since:** api v1

## Fields

As sent by the client:

- `client_nonce_b64` (string, required)
- `payment_proof` (string or null, optional, default `null`) — Optional `x402` v2 payment proof (or supply via `PAYMENT-SIGNATURE` HTTP header).
- `protocol_version` (integer, optional, default `2`)
- `signature_b64` (string, required)
- `signature_suite` ([`CipherSuiteId`](/api/schemas/cipher-suite-id/), optional, default `"MlDsa87"`)
- `signed_at_ms` (integer, required)

## Used by

- Request body of [`POST /v1/channels/{id}/access/pay`](/api/channels/pay-channel-access/)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/PayChannelAccessRequestDto`
- [REST API overview](/api/)
