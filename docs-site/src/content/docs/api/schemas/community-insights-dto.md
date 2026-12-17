---
title: "CommunityInsightsDto"
description: "Wire type CommunityInsightsDto: Accountless `GET /v1/communities/{id}/insights` response (`docs/design/04-reading-and-finding.md` §3.4)."
kind: schema
status: stable
since: "release 0.1.6"
source: generated
---

`CommunityInsightsDto` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate. Accountless `GET /v1/communities/{id}/insights` response (`docs/design/04-reading-and-finding.md` §3.4).

**Status:** stable · **Since:** release 0.1.6 or later

## Fields

As returned by the server. A `null`-able field is still always present.

- `as_of_ms` (integer, always present)
- `community_id` (string, always present)
- `counting_since` (string, always present) — First UTC calendar day on which the store began recording insights (`"YYYY-MM-DD"`).
- `last_30_days` ([`InsightsWindowDto`](/api/schemas/insights-window-dto/), always present)
- `last_7_days` ([`InsightsWindowDto`](/api/schemas/insights-window-dto/), always present)
- `member_count` (integer, always present)
- `slug` (string, always present)

## Used by

- Response of [`GET /v1/communities/{id}/insights`](/api/community/get-community-insights/)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/CommunityInsightsDto`
- [REST API overview](/api/)
