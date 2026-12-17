---
title: "CreateMarketListingDto"
description: "Wire type CreateMarketListingDto: its JSON fields, types and where the API uses it."
kind: schema
status: stable
since: "release 0.1.6"
source: generated
---

`CreateMarketListingDto` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate.

**Status:** stable · **Since:** release 0.1.6 or later

## Fields

As sent by the client:

- `attributes` (object of string, optional, default `{}`)
- `city` (string or null, optional) — Optional city or town name (requires `country`).
- `client_nonce_b64` (string, required)
- `country` (string or null, optional) — Optional ISO 3166-1 alpha-2 country code (e.g. `US`, `PT`, `IL`). Setting any structured place field requires `protocol_version = 2` signed under `bba-market-create-v2`.
- `currency` (string, optional, default `"USD"`)
- `grounding` ([`GroundingKind`](/api/schemas/grounding-kind/) or null, optional)
- `lat` (number or null, optional)
- `location_label` (string or null, optional)
- `lon` (number or null, optional)
- `markdown_body` (string, required)
- `neighborhood` (string or null, optional) — Optional neighborhood, borough, or district (requires `country` and `city`).
- `price_cents` (integer or null, optional)
- `protocol_version` (always `2`, optional, default `2`)
- `region` (string or null, optional) — Optional state, province, or administrative region (requires `country`).
- `remote` (boolean, optional, default `false`)
- `section` ([`MarketSection`](/api/schemas/market-section/), required)
- `signature_b64` (string, required)
- `signature_suite` ([`CipherSuiteId`](/api/schemas/cipher-suite-id/), optional, default `"MlDsa87"`)
- `signed_at_ms` (integer, required)
- `tags` (array of string, optional, default `[]`)
- `title` (string, required)

## Used by

- Request body of [`POST /v1/market/listings`](/api/market/create-market-listing/)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/CreateMarketListingDto`
- [REST API overview](/api/)
