---
title: "ItemRedeliverRequestDto"
description: "Wire type ItemRedeliverRequestDto: Signed v2 request body for `POST /v1/items/{id}/redeliver` (`bba-item-redeliver-v2`)."
kind: schema
status: stable
since: "release 0.1.6"
source: generated
---

`ItemRedeliverRequestDto` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate. Signed v2 request body for `POST /v1/items/{id}/redeliver` (`bba-item-redeliver-v2`).

**Status:** stable · **Since:** release 0.1.6 or later

## Fields

As sent by the client:

- `client_nonce_b64` (string, required)
- `protocol_version` (always `2`, optional, default `2`)
- `signature_b64` (string, required)
- `signature_suite` ([`CipherSuiteId`](/api/schemas/cipher-suite-id/), optional, default `"MlDsa87"`)
- `signed_at_ms` (integer, required)

## Used by

- Request body of [`POST /v1/items/{id}/redeliver`](/api/market/request-item-redeliver/)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/ItemRedeliverRequestDto`
- [REST API overview](/api/)
