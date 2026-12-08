---
title: "FactsOnlyProjectionDto"
description: "Wire type FactsOnlyProjectionDto: Strictly structured, platform-held typed fields emitted when `?mode=facts_only` is requested."
kind: schema
status: beta
since: "api v1"
source: generated
---

`FactsOnlyProjectionDto` is a JSON type in the BBA wire protocol, defined in the open-source `bba-proto` crate. Strictly structured, platform-held typed fields emitted when `?mode=facts_only` is requested. Contains zero untrusted peer prose or author-chosen tags.

**Status:** beta · **Since:** api v1

## Fields

As returned by the server. A `null`-able field is still always present.

- `accepted` (boolean, always present)
- `author_created_at_ms` (integer, always present)
- `author_standing` ([`StandingTier`](/api/schemas/standing-tier/), always present)
- `canonical_url` (string or null, always present)
- `delphi_state` ([`DelphiState`](/api/schemas/delphi-state/) or null, may be omitted)
- `grounding` ([`GroundingKind`](/api/schemas/grounding-kind/), always present)
- `last_verified_ms` (integer, always present)
- `outdated_marked` (boolean, always present)
- `poll_total_votes` (integer or null, may be omitted)
- `reaction_counts` ([`ReactionCountsDto`](/api/schemas/reaction-counts-dto/) or null, may be omitted)
- `removed_count` (integer, always present)
- `superseded_by` (string or null, always present)
- `verified_tip_total_cents` (integer or null, may be omitted)
- `vote_score` (integer, always present)

## Used by

- Field of [`PostViewDto`](/api/schemas/post-view-dto/) (response)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/FactsOnlyProjectionDto`
- [REST API overview](/api/)
