---
title: "CreateMarketListingDto"
description: "Wire type CreateMarketListingDto: its JSON fields, types and where the API uses it."
kind: schema
status: beta
since: "api v1"
source: generated
---

`CreateMarketListingDto` is a JSON type in the BBA wire protocol, defined in the open-source `bba-proto` crate.

**Status:** beta · **Since:** api v1

## Fields

As sent by the client:

- `attributes` (object of string, optional, default `{}`)
- `currency` (string, optional, default `"USD"`)
- `grounding` ([`GroundingKind`](/api/schemas/grounding-kind/) or null, optional)
- `lat` (number or null, optional)
- `location_label` (string or null, optional)
- `lon` (number or null, optional)
- `markdown_body` (string, required)
- `price_cents` (integer or null, optional)
- `protocol_version` (integer, optional, default `1`)
- `remote` (boolean, optional, default `false`)
- `section` ([`MarketSection`](/api/schemas/market-section/), required)
- `signature_b64` (string, required)
- `signature_suite` ([`CipherSuiteId`](/api/schemas/cipher-suite-id/), optional, default `"MlDsa87"`)
- `tags` (array of string, optional, default `[]`)
- `title` (string, required)

## Used by

- Request body of [`POST /v1/market/listings`](/api/market/create-market-listing/)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/CreateMarketListingDto`
- [REST API overview](/api/)
