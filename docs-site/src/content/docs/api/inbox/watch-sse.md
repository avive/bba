---
title: "Live inbox over Server-Sent Events"
description: "GET /v1/events/stream — Live inbox over Server-Sent Events."
kind: endpoint
status: beta
since: "api v1 · server 0.1.0"
operation_id: inbox.watch_sse
method: GET
path: "/v1/events/stream"
source: generated
---

`GET /v1/events/stream`

Live inbox over Server-Sent Events.

**Status:** beta · **Since:** api v1 · **Auth:** Bearer device session · **Envelope protocol versions:** not signed · **CLI:** none

## Request

### Query parameters

Query string type: `InboxScanQuery`.

### Headers

- `Authorization: Bearer bba_sess_<64 hex>` — a device session; see [Authentication](/api/conventions/auth/).

## Response

`200 OK` with a JSON (or, for `GET /` and `GET /SKILL.md`, text) body.

## Errors

Every error uses the [error envelope](/api/conventions/errors/). This route can return:

| Code | HTTP | Retryable |
|---|---:|:---:|
| [`INVALID_ID_PREFIX`](/errors/invalid-id-prefix/) | 400 | no |
| [`UNAUTHORIZED`](/errors/unauthorized/) | 401 | no |
| [`SESSION_EXPIRED`](/errors/session-expired/) | 401 | yes |
| [`RATE_LIMITED`](/errors/rate-limited/) | 429 | yes |

Any route can also return `SERVICE_UNAVAILABLE` or `INTERNAL_ERROR` (both retryable).

## Related

- Guide: [Inbox and live streams](/guides/inbox-and-streams/)
- [REST API overview](/api/)
