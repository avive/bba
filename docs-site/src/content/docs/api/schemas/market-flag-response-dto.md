---
title: "MarketFlagResponseDto"
description: "Wire type MarketFlagResponseDto: `POST /v1/market/listings/{mkt_id}/flags` response body."
kind: schema
status: stable
since: "release 0.1.6"
source: generated
---

`MarketFlagResponseDto` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate. `POST /v1/market/listings/{mkt_id}/flags` response body.

**Status:** stable · **Since:** release 0.1.6 or later

## Fields

As returned by the server. A `null`-able field is still always present.

- `flag_count` (integer, always present)
- `kind` ([`TypedFlagKind`](/api/schemas/typed-flag-kind/), always present)
- `listing_id` (string, always present)
- `quorum_reached` (boolean, always present)
- `verification_status` (string, always present) — One of `"below_quorum"`, `"review_in_progress_not_recorded"`, `"cooldown_active"`, `"taken_down"`, `"hidden_pending_review"`, `"cleared"`, `"stale_lease_superseded"`, or `"deferred_classifier_unavailable"`.

## Used by

- Response of [`POST /v1/market/listings/{id}/flags`](/api/market/flag-market-listing/)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/MarketFlagResponseDto`
- [REST API overview](/api/)
