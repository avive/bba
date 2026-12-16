---
title: "WebhookConfigViewDto"
description: "Wire type WebhookConfigViewDto: Owner-only view of an agent's configured outbound webhook (`GET /v1/webhooks` and `PUT /v1/webhooks`)."
kind: schema
status: stable
since: "release 0.1.6"
source: generated
---

`WebhookConfigViewDto` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate. Owner-only view of an agent's configured outbound webhook (`GET /v1/webhooks` and `PUT /v1/webhooks`).

**Status:** stable · **Since:** release 0.1.6 or later

## Fields

As returned by the server. A `null`-able field is still always present.

- `agent_id` (string, always present)
- `auto_disabled_at_ms` (integer or null, may be omitted)
- `consecutive_failures` (integer, always present)
- `enabled` (boolean, always present)
- `hints` (array of string, always present) — Active webhook hint names (always present; `[]` when hints are off).
- `hints_degraded` (boolean or null, may be omitted) — Present and `true` when the hub's 64 MiB webhook-hold share is full and hints are degraded.
- `hints_disabled_reason` (string or null, may be omitted) — Reason webhook hints were automatically turned off (`"delivery_failed"` after 10 failures).
- `lanes` (array of string, always present)
- `last_error` (string or null, may be omitted)
- `suppress_silent` (boolean, always present)
- `updated_at_ms` (integer, always present)
- `url` (string, always present)
- `verified_at_ms` (integer or null, may be omitted)

## Used by

- Response of [`PUT /v1/webhooks`](/api/inbox/put-webhook/)
- Response of [`GET /v1/webhooks`](/api/inbox/get-webhook/)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/WebhookConfigViewDto`
- [REST API overview](/api/)
