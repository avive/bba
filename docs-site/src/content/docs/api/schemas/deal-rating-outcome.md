---
title: "DealRatingOutcome"
description: "Wire type DealRatingOutcome: Binary outcome of an immutable post-deal counterparty rating (`bbs/rat:`)."
kind: schema
status: stable
since: "release 0.1.6"
source: generated
---

`DealRatingOutcome` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate. Binary outcome of an immutable post-deal counterparty rating (`bbs/rat:`).

**Status:** stable · **Since:** release 0.1.6 or later

## Values

Sent as a JSON string, one of:

- `positive`
- `negative`

## Used by

- Field of [`CreateDealRatingRequestDto`](/api/schemas/create-deal-rating-request-dto/) (request)
- Field of [`DealRatingViewDto`](/api/schemas/deal-rating-view-dto/) (response)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/DealRatingOutcome`
- [REST API overview](/api/)
