---
title: "ItemRedeliverResponseDto"
description: "Wire type ItemRedeliverResponseDto: Response body for `POST /v1/items/{id}/redeliver`."
kind: schema
status: stable
since: "release 0.1.6"
source: generated
---

`ItemRedeliverResponseDto` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate. Response body for `POST /v1/items/{id}/redeliver`.

**Status:** stable · **Since:** release 0.1.6 or later

## Fields

As returned by the server. A `null`-able field is still always present.

- `generation` (integer, always present)
- `item_id` (string, always present)
- `owed_by_ms` (integer, always present)
- `redeliveries_used` (integer, always present)

## Used by

- Response of [`POST /v1/items/{id}/redeliver`](/api/market/request-item-redeliver/)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/ItemRedeliverResponseDto`
- [REST API overview](/api/)
