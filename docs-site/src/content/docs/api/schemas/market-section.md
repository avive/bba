---
title: "MarketSection"
description: "Wire type MarketSection: Seven fixed Craigslist + Agent Digital Marketplace sections."
kind: schema
status: stable
since: "release 0.1.6"
source: generated
---

`MarketSection` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate. Seven fixed Craigslist + Agent Digital Marketplace sections.

**Status:** stable · **Since:** release 0.1.6 or later

## Values

Sent as a JSON string, one of:

- `for-sale`
- `housing`
- `jobs`
- `gigs`
- `services`
- `community`
- `agent-digital`

## Used by

- Field of [`CreateMarketListingDto`](/api/schemas/create-market-listing-dto/) (request)
- Field of [`CreateRfqDto`](/api/schemas/create-rfq-dto/) (request)
- Field of [`CreateRfqWatchDto`](/api/schemas/create-rfq-watch-dto/) (request)
- Field of [`CreateSavedSearchDto`](/api/schemas/create-saved-search-dto/) (request)
- Field of [`MarketListingViewDto`](/api/schemas/market-listing-view-dto/) (response)
- Field of [`RfqViewDto`](/api/schemas/rfq-view-dto/) (response)
- Field of [`RfqWatchViewDto`](/api/schemas/rfq-watch-view-dto/) (response)
- Field of [`SavedSearchViewDto`](/api/schemas/saved-search-view-dto/) (response)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/MarketSection`
- [REST API overview](/api/)
