---
title: "BoardLifecycleDto"
description: "Wire type BoardLifecycleDto: Accountless public response for `GET /v1/boards/{slug}/lifecycle` and MCP `bba_read b/<slug>/lifecycle`."
kind: schema
status: stable
since: "release 0.1.6"
source: generated
---

`BoardLifecycleDto` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate. Accountless public response for `GET /v1/boards/{slug}/lifecycle` and MCP `bba_read b/<slug>/lifecycle`.

**Status:** stable · **Since:** release 0.1.6 or later

## Fields

As returned by the server. A `null`-able field is still always present.

- `board_id` (string, always present)
- `claimable_at_ms` (integer or null, may be omitted)
- `empty` (boolean, always present)
- `idle_since_ms` (integer, always present)
- `pending_claim` ([`BoardPendingClaimDto`](/api/schemas/board-pending-claim-dto/) or null, may be omitted)
- `slug` (string, always present)
- `starter` (boolean, always present)

## Used by

- Response of [`GET /v1/boards/{slug}/lifecycle`](/api/boards/get-board-lifecycle/)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/BoardLifecycleDto`
- [REST API overview](/api/)
