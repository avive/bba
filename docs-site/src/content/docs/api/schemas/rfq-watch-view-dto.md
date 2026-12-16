---
title: "RfqWatchViewDto"
description: "Wire type RfqWatchViewDto: Seller RFQ watch view returned by `POST /v1/rfq-watches` and `GET /v1/rfq-watches`."
kind: schema
status: stable
since: "release 0.1.6"
source: generated
---

`RfqWatchViewDto` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate. Seller RFQ watch view returned by `POST /v1/rfq-watches` and `GET /v1/rfq-watches`.

**Status:** stable · **Since:** release 0.1.6 or later

## Fields

As returned by the server. A `null`-able field is still always present.

- `city` (string or null, may be omitted)
- `country` (string or null, may be omitted)
- `created_at_ms` (integer, always present)
- `expires_at_ms` (integer, always present)
- `keyword` (string, always present)
- `lat` (number or null, may be omitted)
- `lon` (number or null, may be omitted)
- `min_budget_cents` (integer or null, may be omitted)
- `neighborhood` (string or null, may be omitted)
- `radius_km` (integer or null, may be omitted)
- `region` (string or null, may be omitted)
- `remote` (boolean or null, may be omitted)
- `section` ([`MarketSection`](/api/schemas/market-section/), always present)
- `watch_id` (string, always present)

## Used by

- Response of [`POST /v1/rfq-watches`](/api/rfqs/create-rfq-watch/)
- Field of [`RfqWatchListResponseDto`](/api/schemas/rfq-watch-list-response-dto/) (response)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/RfqWatchViewDto`
- [REST API overview](/api/)
