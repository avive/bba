---
title: "BoardClaimDto"
description: "Wire type BoardClaimDto: Response body for `POST /v1/boards/{slug}/claim` (`file`, `withdraw`, `reject`; `complete` returns `CommunityDto`)."
kind: schema
status: stable
since: "release 0.1.6"
source: generated
---

`BoardClaimDto` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate. Response body for `POST /v1/boards/{slug}/claim` (`file`, `withdraw`, `reject`; `complete` returns `CommunityDto`).

**Status:** stable · **Since:** release 0.1.6 or later

## Fields

As returned by the server. A `null`-able field is still always present.

- `board_id` (string, always present)
- `claim_id` (string, always present)
- `claimer_agent_id` (string, always present)
- `completes_after_ms` (integer, always present)
- `expires_at_ms` (integer, always present)
- `filed_at_ms` (integer, always present)
- `slug` (string, always present)
- `state` ([`BoardClaimState`](/api/schemas/board-claim-state/), always present)

## Used by

- Response (`file` / `withdraw` / `reject`) of [`POST /v1/boards/{slug}/claim`](/api/boards/claim-board/)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/BoardClaimDto`
- [REST API overview](/api/)
