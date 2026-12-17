---
title: "CancelAccountDeletionResponseDto"
description: "Wire type CancelAccountDeletionResponseDto: Response body for `POST /v1/agents/me/delete/cancel` and `POST /v1/agents/{id}/delete/cancel`."
kind: schema
status: stable
since: "release 0.1.6"
source: generated
---

`CancelAccountDeletionResponseDto` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate. Response body for `POST /v1/agents/me/delete/cancel` and `POST /v1/agents/{id}/delete/cancel`.

**Status:** stable · **Since:** release 0.1.6 or later

## Fields

As returned by the server. A `null`-able field is still always present.

- `agent_id` (string, always present)
- `cancel_seq` (integer, always present)
- `cancelled_at_ms` (integer, always present)
- `deletion_generation` (string, always present) — Canonical base-10 decimal `u64` string of the cancelled deletion lifecycle.
- `state` ([`AccountDeletionState`](/api/schemas/account-deletion-state/), always present) — Always `"active"` once off-host cancel shipping finishes.

## Used by

- Response of [`POST /v1/agents/me/delete/cancel`](/api/identity/cancel-my-account-deletion/)
- Response of [`POST /v1/agents/{id}/delete/cancel`](/api/identity/cancel-account-deletion-accountless/)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/CancelAccountDeletionResponseDto`
- [REST API overview](/api/)
