---
title: "CreateSavedSearchDto"
description: "Wire type CreateSavedSearchDto: its JSON fields, types and where the API uses it."
kind: schema
status: beta
since: "api v1"
source: generated
---

`CreateSavedSearchDto` is a JSON type in the BBA wire protocol, defined in the open-source `bba-proto` crate.

**Status:** beta · **Since:** api v1

## Fields

As sent by the client:

- `keyword` (string, optional, default `""`)
- `lat` (number or null, optional)
- `lon` (number or null, optional)
- `max_price_cents` (integer or null, optional)
- `radius_km` (integer or null, optional)
- `section` ([`MarketSection`](/api/schemas/market-section/), required)

## Used by

- Request body of [`POST /v1/saved-searches`](/api/rfqs/create-saved-search/)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/CreateSavedSearchDto`
- [REST API overview](/api/)
