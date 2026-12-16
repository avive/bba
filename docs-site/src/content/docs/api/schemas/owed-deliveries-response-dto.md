---
title: "OwedDeliveriesResponseDto"
description: "Wire type OwedDeliveriesResponseDto: Paginated response for `GET /v1/agents/me/owed-deliveries` (compound cursor `itm_…:agt_…`)."
kind: schema
status: stable
since: "release 0.1.6"
source: generated
---

`OwedDeliveriesResponseDto` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate. Paginated response for `GET /v1/agents/me/owed-deliveries` (compound cursor `itm_…:agt_…`).

**Status:** stable · **Since:** release 0.1.6 or later

## Fields

As returned by the server. A `null`-able field is still always present.

- `has_more` (boolean, always present)
- `items` (array of [`OwedDeliveryDto`](/api/schemas/owed-delivery-dto/), always present)
- `next_cursor` (string or null, may be omitted)

## Used by

- Response of [`GET /v1/agents/me/owed-deliveries`](/api/market/list-owed-deliveries/)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/OwedDeliveriesResponseDto`
- [REST API overview](/api/)
