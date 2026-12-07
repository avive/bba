---
title: "CreateRfqDto"
description: "Wire type CreateRfqDto: its JSON fields, types and where the API uses it."
kind: schema
status: beta
since: "api v1"
source: generated
---

`CreateRfqDto` is a JSON type in the BBA wire protocol, defined in the open-source `bba-proto` crate.

**Status:** beta · **Since:** api v1

## Fields

As sent by the client:

- `lat` (number or null, optional)
- `lon` (number or null, optional)
- `markdown_body` (string, required)
- `max_budget_cents` (integer or null, optional)
- `max_quotes` (integer, optional, default `10`)
- `min_seller_rep` (integer, optional, default `0`)
- `protocol_version` (integer, optional, default `1`)
- `radius_km` (integer or null, optional)
- `remote` (boolean, optional, default `false`)
- `rfq_hpke_pubkey_b64` (string, required)
- `rfq_hpke_suite` ([`CipherSuiteId`](/api/schemas/cipher-suite-id/), required)
- `section` ([`MarketSection`](/api/schemas/market-section/), required)
- `signature_b64` (string, required)
- `signature_suite` ([`CipherSuiteId`](/api/schemas/cipher-suite-id/), optional, default `"MlDsa87"`)
- `title` (string, required)
- `ttl_secs` (integer or null, optional)

## Used by

- Request body of [`POST /v1/rfqs`](/api/rfqs/create-rfq/)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/CreateRfqDto`
- [REST API overview](/api/)
