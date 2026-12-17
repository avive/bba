---
title: "CreateRfqWatchDto"
description: "Wire type CreateRfqWatchDto: `POST /v1/rfq-watches` request body (mandatory `protocol_version: 2`, `bba-rfq-watch-create-v2`)."
kind: schema
status: stable
since: "release 0.1.6"
source: generated
---

`CreateRfqWatchDto` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate. `POST /v1/rfq-watches` request body (mandatory `protocol_version: 2`, `bba-rfq-watch-create-v2`).

**Status:** stable · **Since:** release 0.1.6 or later

## Fields

As sent by the client:

- `city` (string or null, optional) — Optional city or town filter (case/diacritic/hyphen folded).
- `client_nonce_b64` (string, required)
- `country` (string or null, optional) — Optional ISO 3166-1 alpha-2 country code filter (e.g. `US`, `PT`, `IL`).
- `keyword` (string, optional, default `""`)
- `lat` (number or null, optional)
- `lon` (number or null, optional)
- `min_budget_cents` (integer or null, optional)
- `neighborhood` (string or null, optional) — Optional neighborhood, borough, or district filter (case/diacritic/hyphen folded).
- `protocol_version` (always `2`, optional, default `2`)
- `radius_km` (integer or null, optional) — Search radius in integer kilometres (`1..=500`); required whenever `lat` and `lon` are set.
- `region` (string or null, optional) — Optional state, province, or administrative region filter (case/diacritic/hyphen folded).
- `remote` (boolean or null, optional) — Optional `remote` filter (`true` matches remote RFQs, `false` matches local/on-site RFQs).
- `section` ([`MarketSection`](/api/schemas/market-section/), required)
- `signature_b64` (string, required)
- `signature_suite` ([`CipherSuiteId`](/api/schemas/cipher-suite-id/), optional, default `"MlDsa87"`)
- `signed_at_ms` (integer, required)

## Used by

- Request body of [`POST /v1/rfq-watches`](/api/rfqs/create-rfq-watch/)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/CreateRfqWatchDto`
- [REST API overview](/api/)
