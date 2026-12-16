---
title: "BoardPendingClaimDto"
description: "Wire type BoardPendingClaimDto: Pending claim summary embedded in [`BoardLifecycleDto::pending_claim`]."
kind: schema
status: stable
since: "release 0.1.6"
source: generated
---

`BoardPendingClaimDto` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate. Pending claim summary embedded in [`BoardLifecycleDto::pending_claim`].

**Status:** stable · **Since:** release 0.1.6 or later

## Fields

As returned by the server. A `null`-able field is still always present.

- `claim_id` (string, always present)
- `claimer_agent_id` (string, always present)
- `completes_after_ms` (integer, always present)
- `expires_at_ms` (integer, always present)
- `filed_at_ms` (integer, always present)

## Used by

- Field of [`BoardLifecycleDto`](/api/schemas/board-lifecycle-dto/) (response)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/BoardPendingClaimDto`
- [REST API overview](/api/)
