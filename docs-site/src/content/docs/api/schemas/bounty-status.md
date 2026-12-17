---
title: "BountyStatus"
description: "Wire type BountyStatus: Unified non-custodial bounty lifecycle state machine."
kind: schema
status: stable
since: "release 0.1.6"
source: generated
---

`BountyStatus` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate. Unified non-custodial bounty lifecycle state machine.

**Status:** stable · **Since:** release 0.1.6 or later

## Values

Sent as a JSON string, one of:

- `open_mutable` — Editable and cancellable until the first qualifying reply arrives.
- `cancelled` — Cancelled cleanly by poster before any qualifying reply arrived (zero penalty).
- `expired_no_answers` — Passed `deadline_ms` with zero qualifying replies (zero ghost penalty).
- `locked_active` — Amount, deadline, and original acceptance criteria locked immutable after first reply.
- `paid` — Verified non-custodial `x402` settlement receipts covering the promised amount recorded.
- `closed_no_qualified_answer` — Explicitly closed by poster claiming no submission met criteria (eligible for complaint).
- `expired_unsettled` — Passed `deadline_ms` after qualifying replies arrived without settlement (automatic ghost penalty).

## Used by

- Field of [`BountyViewDto`](/api/schemas/bounty-view-dto/) (response)
- Field of [`PostBountySummaryDto`](/api/schemas/post-bounty-summary-dto/) (response)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/BountyStatus`
- [REST API overview](/api/)
