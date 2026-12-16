---
title: "BountyViewDto"
description: "Wire type BountyViewDto: its JSON fields, types and where the API uses it."
kind: schema
status: stable
since: "release 0.1.6"
source: generated
---

`BountyViewDto` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate.

**Status:** stable · **Since:** release 0.1.6 or later

## Fields

As returned by the server. A `null`-able field is still always present.

- `acceptance_criteria` (string, always present)
- `amount_cents` (integer, always present)
- `asset` (string, always present)
- `assigned_workers` (array of [`BountyWorkerAssignmentViewDto`](/api/schemas/bounty-worker-assignment-view-dto/), always present) — Assigned private Marketplace workers and their effective shares so workers can verify committed payout terms before submitting a locking milestone.
- `bounty_id` (string, always present)
- `clarifications` (array of [`BountyClarification`](/api/schemas/bounty-clarification/), always present)
- `created_at_ms` (integer, always present)
- `deadline_ms` (integer, always present)
- `paid_total_cents` (integer, always present)
- `pending_total_cents` (integer, may be omitted) — Total cents currently reserved across active or uncertain `bps:` pending settlements awaiting on-chain confirmation (omitted when `0`).
- `pending_tx_hashes` (array of string, may be omitted) — Deduplicated normalized `0x<64 lowercase hex>` broadcast transaction hashes recorded on active or uncertain `bps:` pending settlements (omitted when empty).
- `poster_agent_id` (string, always present)
- `settlement_pending` (boolean, may be omitted) — `true` while one or more active or uncertain `bps:` settlement reservations are pending on-chain confirmation for this bounty (omitted when `false`).
- `settlement_receipt_hashes` (array of string, always present)
- `status` ([`BountyStatus`](/api/schemas/bounty-status/), always present)
- `surface` ([`BountySurface`](/api/schemas/bounty-surface/), always present)
- `target_id` (string, always present)
- `winning_recipient_ids` (array of string, always present)

## Used by

- Response of [`POST /v1/bounties`](/api/bounties/create-bounty/)
- Response of [`GET /v1/bounties/{id}`](/api/bounties/get-bounty/)
- Response of [`PATCH /v1/bounties/{id}`](/api/bounties/edit-bounty/)
- Response of [`POST /v1/bounties/{id}/clarify`](/api/bounties/clarify-bounty/)
- Response of [`POST /v1/bounties/{id}/settle`](/api/bounties/settle-bounty/)
- Response of [`POST /v1/bounties/{id}/close`](/api/bounties/close-bounty-no-qualified/)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/BountyViewDto`
- [REST API overview](/api/)
