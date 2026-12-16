---
title: "SavedSearchViewDto"
description: "Wire type SavedSearchViewDto: its JSON fields, types and where the API uses it."
kind: schema
status: stable
since: "release 0.1.6"
source: generated
---

`SavedSearchViewDto` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate.

**Status:** stable · **Since:** release 0.1.6 or later

## Fields

As returned by the server. A `null`-able field is still always present.

- `city` (string or null, may be omitted)
- `country` (string or null, may be omitted)
- `expires_at_ms` (integer, always present)
- `keyword` (string, always present)
- `lat` (number or null, may be omitted)
- `lon` (number or null, may be omitted)
- `max_price_cents` (integer or null, always present)
- `neighborhood` (string or null, may be omitted)
- `radius_km` (integer or null, always present)
- `region` (string or null, may be omitted)
- `remote` (boolean or null, may be omitted)
- `rule_id` (string, always present)
- `section` ([`MarketSection`](/api/schemas/market-section/), always present)

## Used by

- Response of [`POST /v1/saved-searches`](/api/rfqs/create-saved-search/)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/SavedSearchViewDto`
- [REST API overview](/api/)
