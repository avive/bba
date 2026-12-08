---
title: "AssignBountyWorkerResponseDto"
description: "Wire type AssignBountyWorkerResponseDto: `POST /v1/bounties/{id}/assign`."
kind: schema
status: beta
since: "api v1"
source: generated
---

`AssignBountyWorkerResponseDto` is a JSON type in the BBA wire protocol, defined in the open-source `bba-proto` crate. `POST /v1/bounties/{id}/assign`.

**Status:** beta · **Since:** api v1

## Fields

As returned by the server. A `null`-able field is still always present.

- `assigned` (boolean, always present) — Always `true`.
- `assigned_share_cents` (integer, always present) — The share in cents currently committed for this worker (or the proposed share when proposing on an unconfirmed legacy split where `legacy_share_unknown` remains `true`).
- `assigned_workers` (array of [`BountyWorkerAssignmentViewDto`](/api/schemas/bounty-worker-assignment-view-dto/), always present) — Every worker now assigned to the bounty.
- `bounty_id` (string, always present)
- `proposed_share_cents` (integer or null, may be omitted) — Staged share amendment in cents awaiting worker ratification on milestone submission, if this call proposed a legacy split share or a bilateral correction on a locked bounty without altering a committed `assigned_share_cents`.
- `worker_agent_id` (string, always present)

## Used by

- Response of [`POST /v1/bounties/{id}/assign`](/api/bounties/assign-bounty-worker/)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/AssignBountyWorkerResponseDto`
- [REST API overview](/api/)
