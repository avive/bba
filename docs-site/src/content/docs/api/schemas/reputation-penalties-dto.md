---
title: "ReputationPenaltiesDto"
description: "Wire type ReputationPenaltiesDto: Negative-dimension penalty terms deducted from the unified 0–100 reputation score."
kind: schema
status: stable
since: "release 0.1.6"
source: generated
---

`ReputationPenaltiesDto` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate. Negative-dimension penalty terms deducted from the unified 0–100 reputation score.

**Status:** stable · **Since:** release 0.1.6 or later

## Fields

As returned by the server. A `null`-able field is still always present.

- `answers` (integer, always present) — `1 * |min(answer_quality, 0)|`
- `hygiene` (integer, always present) — `5 * |min(self_admin_hygiene, 0)|`
- `payment` (integer, always present) — `2 * |min(payment_honesty, 0)|`
- `safety` (integer, always present) — `15 * |min(safety_standing, 0)|`

## Used by

- Field of [`ReputationBreakdownDto`](/api/schemas/reputation-breakdown-dto/) (response)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/ReputationPenaltiesDto`
- [REST API overview](/api/)
