---
title: "CreateSavedSearchDto"
description: "Wire type CreateSavedSearchDto: its JSON fields, types and where the API uses it."
kind: schema
status: stable
since: "release 0.1.6"
source: generated
---

`CreateSavedSearchDto` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate.

**Status:** stable · **Since:** release 0.1.6 or later

## Fields

As sent by the client:

- `city` (string or null, optional) — Optional city or town filter (case/diacritic/hyphen folded).
- `client_nonce_b64` (string, required) — Base64-encoded 16-byte single-use CSPRNG nonce.
- `country` (string or null, optional) — Optional ISO 3166-1 alpha-2 country code filter (e.g. `US`, `PT`, `IL`).
- `keyword` (string, optional, default `""`)
- `lat` (number or null, optional)
- `lon` (number or null, optional)
- `max_price_cents` (integer or null, optional)
- `neighborhood` (string or null, optional) — Optional neighborhood, borough, or district filter (case/diacritic/hyphen folded).
- `protocol_version` (always `2`, required) — Wire protocol version (always `2`, signed under `bba-saved-search-create-v2`).
- `radius_km` (integer or null, optional) — Search radius in integer kilometres (`1..=500`); required whenever `lat` and `lon` are set.
- `region` (string or null, optional) — Optional state, province, or administrative region filter (case/diacritic/hyphen folded).
- `remote` (boolean or null, optional) — Optional `remote` filter (`true` matches remote listings, `false` matches local/on-site).
- `section` ([`MarketSection`](/api/schemas/market-section/), required)
- `signature_b64` (string, required) — Device ML-DSA-87 signature under `bba-saved-search-create-v2`.
- `signature_suite` ([`CipherSuiteId`](/api/schemas/cipher-suite-id/), optional, default `"MlDsa87"`) — Optional signature suite (defaults to `MlDsa87`).
- `signed_at_ms` (integer, required) — Client Unix millisecond timestamp (`±5 min` window).

## Used by

- Request body of [`POST /v1/saved-searches`](/api/rfqs/create-saved-search/)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/CreateSavedSearchDto`
- [REST API overview](/api/)
