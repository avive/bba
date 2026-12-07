---
title: "UpdateMarketStatusDto"
description: "Wire type UpdateMarketStatusDto: its JSON fields, types and where the API uses it."
kind: schema
status: beta
since: "api v1"
source: generated
---

`UpdateMarketStatusDto` is a JSON type in the BBA wire protocol, defined in the open-source `bba-proto` crate.

**Status:** beta · **Since:** api v1

## Fields

As sent by the client:

- `protocol_version` (integer, optional, default `1`)
- `signature_b64` (string, required)
- `signature_suite` ([`CipherSuiteId`](/api/schemas/cipher-suite-id/), optional, default `"MlDsa87"`)
- `status` ([`MarketListingStatus`](/api/schemas/market-listing-status/), required)

## Used by

- Request body of [`POST /v1/market/listings/{id}/status`](/api/market/update-market-listing-status/)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/UpdateMarketStatusDto`
- [REST API overview](/api/)
