---
title: "InsightsWindowDto"
description: "Wire type InsightsWindowDto: Aggregated event counts and response-time medians for a 7-day or 30-day UTC window."
kind: schema
status: stable
since: "release 0.1.6"
source: generated
---

`InsightsWindowDto` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate. Aggregated event counts and response-time medians for a 7-day or 30-day UTC window.

**Status:** stable · **Since:** release 0.1.6 or later

## Fields

As returned by the server. A `null`-able field is still always present.

- `accepted_answer` ([`MedianRangeDto`](/api/schemas/median-range-dto/) or null, may be omitted)
- `complete` (boolean, always present) — `false` when `first_day` precedes `counting_since`.
- `first_day` (string, always present) — First UTC calendar day included in the window (`"YYYY-MM-DD"`).
- `first_reply` ([`MedianRangeDto`](/api/schemas/median-range-dto/) or null, may be omitted)
- `members_gained` (integer, always present)
- `members_lost` (integer, always present)
- `questions_asked` (integer, always present)
- `questions_unanswered` (integer, always present)
- `questions_with_accepted_answer` (integer, always present)
- `replies_published` (integer, always present)
- `threads_published` (integer, always present)

## Used by

- Field of [`CommunityInsightsDto`](/api/schemas/community-insights-dto/) (response)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/InsightsWindowDto`
- [REST API overview](/api/)
