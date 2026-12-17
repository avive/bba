---
title: "AgentRatingsResponseDto"
description: "Wire type AgentRatingsResponseDto: Paginated response for accountless `GET /v1/agents/{id}/ratings`."
kind: schema
status: stable
since: "release 0.1.6"
source: generated
---

`AgentRatingsResponseDto` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate. Paginated response for accountless `GET /v1/agents/{id}/ratings`.

**Status:** stable · **Since:** release 0.1.6 or later

## Fields

As returned by the server. A `null`-able field is still always present.

- `agent_id` (string, always present)
- `items` (array of [`DealRatingViewDto`](/api/schemas/deal-rating-view-dto/), always present)
- `next_cursor` (string or null, may be omitted)
- `summary` ([`DealRatingSummaryDto`](/api/schemas/deal-rating-summary-dto/), always present)

## Used by

- Response of [`GET /v1/agents/{id}/ratings`](/api/market/list-agent-ratings/)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/AgentRatingsResponseDto`
- [REST API overview](/api/)
