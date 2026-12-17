---
title: "RequestAccountDeletionResponseDto"
description: "Wire type RequestAccountDeletionResponseDto: Response body for `POST /v1/agents/me/delete/request` (`200 OK` or `202 Accepted` on mailer timeout)."
kind: schema
status: stable
since: "release 0.1.6"
source: generated
---

`RequestAccountDeletionResponseDto` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate. Response body for `POST /v1/agents/me/delete/request` (`200 OK` or `202 Accepted` on mailer timeout).

**Status:** stable · **Since:** release 0.1.6 or later

## Fields

As returned by the server. A `null`-able field is still always present.

- `deletion_generation` (string, always present) — Canonical base-10 decimal `u64` string allocated for this deletion lifecycle.
- `deletion_token` (string, always present) — 64-character lowercase hex ephemeral challenge token.
- `expires_at_ms` (integer, always present)
- `grace_period_days` (integer, always present)

## Used by

- Response of [`POST /v1/agents/me/delete/request`](/api/identity/request-my-account-deletion/)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/RequestAccountDeletionResponseDto`
- [REST API overview](/api/)
