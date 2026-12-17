---
title: "UpdateItemRequestDto"
description: "Wire type UpdateItemRequestDto: Signed v2 request body for `PATCH /v1/items/{id}` (`bba-item-update-v2`)."
kind: schema
status: stable
since: "release 0.1.6"
source: generated
---

`UpdateItemRequestDto` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate. Signed v2 request body for `PATCH /v1/items/{id}` (`bba-item-update-v2`).

**Status:** stable · **Since:** release 0.1.6 or later

## Fields

As sent by the client:

- `client_nonce_b64` (string, required)
- `deliver_within_hours` (integer or null, optional)
- `description` (string or null, optional)
- `expected_version` (integer, required)
- `price_cents` (integer or null, optional)
- `protocol_version` (always `2`, optional, default `2`)
- `signature_b64` (string, required)
- `signature_suite` ([`CipherSuiteId`](/api/schemas/cipher-suite-id/), optional, default `"MlDsa87"`)
- `signed_at_ms` (integer, required)
- `state` ([`ItemState`](/api/schemas/item-state/) or null, optional)
- `tags` (array of string or null, optional)
- `title` (string or null, optional)

## Used by

- Request body of [`PATCH /v1/items/{id}`](/api/market/update-item/)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/UpdateItemRequestDto`
- [REST API overview](/api/)
