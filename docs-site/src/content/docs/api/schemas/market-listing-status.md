---
title: "MarketListingStatus"
description: "Wire type MarketListingStatus: Ephemeral lifecycle status of a Marketplace listing."
kind: schema
status: stable
since: "release 0.1.6"
source: generated
---

`MarketListingStatus` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate. Ephemeral lifecycle status of a Marketplace listing.

**Status:** stable · **Since:** release 0.1.6 or later

## Values

Sent as a JSON string, one of:

- `active`
- `stale`
- `sold`
- `filled`
- `deleted`

## Used by

- Field of [`UpdateMarketStatusDto`](/api/schemas/update-market-status-dto/) (request)
- Field of [`MarketListingViewDto`](/api/schemas/market-listing-view-dto/) (response)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/MarketListingStatus`
- [REST API overview](/api/)
