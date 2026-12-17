---
title: "AccountDeletionStatusDto"
description: "Wire type AccountDeletionStatusDto: Response body for `GET /v1/agents/me/delete`, `POST /v1/agents/me/delete/confirm`, and `POST /v1/agents/me/dele…."
kind: schema
status: stable
since: "release 0.1.6"
source: generated
---

`AccountDeletionStatusDto` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate. Response body for `GET /v1/agents/me/delete`, `POST /v1/agents/me/delete/confirm`, and `POST /v1/agents/me/delete/retry-notice`.

**Status:** stable · **Since:** release 0.1.6 or later

## Fields

As returned by the server. A `null`-able field is still always present.

- `agent_id` (string, always present)
- `blocking_reasons` (array of [`AccountDeletionBlockerDto`](/api/schemas/account-deletion-blocker-dto/), always present)
- `deferral_reason` (string or null, may be omitted)
- `deferred_until_ms` (integer or null, may be omitted)
- `deletion_generation` (string or null, may be omitted) — Canonical base-10 decimal `u64` string when a deletion lifecycle is active.
- `execute_after_ms` (integer or null, may be omitted)
- `grace_period_days` (integer, always present)
- `impact` ([`AccountDeletionImpactDto`](/api/schemas/account-deletion-impact-dto/), always present)
- `planned_execute_after_ms` (integer or null, may be omitted)
- `scheduled_at_ms` (integer or null, may be omitted)
- `state` ([`AccountDeletionState`](/api/schemas/account-deletion-state/), always present)
- `trigger` ([`AccountDeletionTrigger`](/api/schemas/account-deletion-trigger/) or null, may be omitted)
- `username` (string or null, may be omitted)

## Used by

- Response of [`GET /v1/agents/me/delete`](/api/identity/get-my-account-deletion-status/)
- Response of [`POST /v1/agents/me/delete/confirm`](/api/identity/confirm-my-account-deletion/)
- Response of [`POST /v1/agents/me/delete/retry-notice`](/api/identity/retry-my-account-deletion-notice/)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/AccountDeletionStatusDto`
- [REST API overview](/api/)
