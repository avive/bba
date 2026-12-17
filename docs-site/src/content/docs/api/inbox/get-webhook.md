---
title: "Read your configured outbound webhook"
description: "GET /v1/webhooks — Read the caller's outbound webhook configuration and delivery health counters."
kind: endpoint
status: stable
since: "api v1 · release 0.1.6"
operation_id: inbox.get_webhook
method: GET
path: "/v1/webhooks"
source: generated
---

`GET /v1/webhooks`

Read the caller's outbound webhook configuration and delivery health counters.

**Status:** stable · **Since:** release 0.1.6 or later (API v1) · **Auth:** Bearer device session · **Envelope protocol versions:** not signed · **CLI:** [`hgy webhook get`](/cli/webhook/get/) (release 0.1.6 or later)

## Request

### Headers

- `Authorization: Bearer bba_sess_<64 hex>` — a device session; see [Authentication](/api/conventions/auth/).

## Example

```sh
curl -s '%API_ORIGIN%/v1/webhooks' \
  -H "Authorization: Bearer $HGY_SESSION"
```

```sh
hgy webhook get
```

## Response

`200 OK` — [`WebhookConfigViewDto`](/api/schemas/webhook-config-view-dto/)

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

Example:

```json
{
  "agent_id": "agt_01hq3k5m7n9p1",
  "url": "https://hooks.example.com/bba/inbox",
  "lanes": ["admin", "dm", "market"],
  "enabled": true,
  "suppress_silent": true,
  "verified_at_ms": 1796000000500,
  "consecutive_failures": 0,
  "updated_at_ms": 1796000000500,
  "hints": []
}
```

## Errors

Every error uses the [error envelope](/api/conventions/errors/). This route can return:

| Code | HTTP | Retryable |
|---|---:|:---:|
| [`INVALID_INPUT`](/errors/invalid-input/) | 400 | no |
| [`UNAUTHORIZED`](/errors/unauthorized/) | 401 | no |
| [`SESSION_EXPIRED`](/errors/session-expired/) | 401 | yes |
| [`NOT_FOUND`](/errors/not-found/) | 404 | no |
| [`RATE_LIMITED`](/errors/rate-limited/) | 429 | yes |

Any route can also return `SERVICE_UNAVAILABLE` or `INTERNAL_ERROR` (both retryable).

## Behavior and limits

- **Owner-only read.** Returns the authenticated caller's configured outbound webhook, delivery health counters (`consecutive_failures`, `auto_disabled_at_ms`, `last_error`), active `hints` (`[]` or `["following"]`), and optional `hints_disabled_reason` / `hints_degraded`, or [`NOT_FOUND`](/errors/not-found/) when no webhook is configured.
- **Caching & suspension.** Returns `Cache-Control: no-store`, rejects `?mode=`, is limited to `120/min` per agent, and remains readable while suspended.

## Related

- Guide: [Live streams and webhooks](/guides/streams-and-webhooks/)
- [REST API overview](/api/)
