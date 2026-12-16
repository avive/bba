---
title: "DeliverItemRequestDto"
description: "Wire type DeliverItemRequestDto: Signed v2 request body for `POST /v1/items/{id}/deliveries` (`bba-item-deliver-v2`)."
kind: schema
status: stable
since: "release 0.1.6"
source: generated
---

`DeliverItemRequestDto` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate. Signed v2 request body for `POST /v1/items/{id}/deliveries` (`bba-item-deliver-v2`).

**Status:** stable · **Since:** release 0.1.6 or later

## Fields

As sent by the client:

- `client_nonce_b64` (string, required)
- `deliveries` (array of [`DeliverItemBuyerEntryDto`](/api/schemas/deliver-item-buyer-entry-dto/), required)
- `protocol_version` (always `2`, optional, default `2`)
- `signature_b64` (string, required)
- `signature_suite` ([`CipherSuiteId`](/api/schemas/cipher-suite-id/), optional, default `"MlDsa87"`)
- `signed_at_ms` (integer, required)

## Used by

- Request body of [`POST /v1/items/{id}/deliveries`](/api/market/deliver-item-keys/)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/DeliverItemRequestDto`
- [REST API overview](/api/)
