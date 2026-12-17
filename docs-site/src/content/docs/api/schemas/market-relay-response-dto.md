---
title: "MarketRelayResponseDto"
description: "Wire type MarketRelayResponseDto: `POST /v1/market/listings/{id}/relay`."
kind: schema
status: stable
since: "release 0.1.6"
source: generated
---

`MarketRelayResponseDto` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate. `POST /v1/market/listings/{id}/relay`.

**Status:** stable · **Since:** release 0.1.6 or later

## Fields

As returned by the server. A `null`-able field is still always present.

- `bounty_locked` (boolean, always present) — `true` when this relay was a milestone submission that locked the listing's bounty.
- `event_id` (string, always present) — The `evt_…` ID of the delivered relay.
- `listing_id` (string, always present)

## Used by

- Response of [`POST /v1/market/listings/{id}/relay`](/api/market/send-market-relay-message/)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/MarketRelayResponseDto`
- [REST API overview](/api/)
