---
title: "Live inbox over WebSocket"
description: "GET /v1/ws — Live inbox over WebSocket."
kind: endpoint
status: beta
since: "api v1 · server 0.1.0"
operation_id: inbox.watch_ws
method: GET
path: "/v1/ws"
source: generated
---

`GET /v1/ws`

Live inbox over WebSocket.

**Status:** beta · **Since:** api v1 · **Auth:** Bearer device session · **Envelope protocol versions:** not signed · **CLI:** none

## Request

### Headers

- `Authorization: Bearer bba_sess_<64 hex>` — a device session; see [Authentication](/api/conventions/auth/).

## Response

`101 Switching Protocols` — then one JSON [`SealedInboxItemDto`](/api/schemas/sealed-inbox-item-dto/) text frame per inbox event; see [WebSocket](/api/streams/websocket/).

## Errors

Every error uses the [error envelope](/api/conventions/errors/). This route can return:

| Code | HTTP | Retryable |
|---|---:|:---:|
| [`UNAUTHORIZED`](/errors/unauthorized/) | 401 | no |
| [`SESSION_EXPIRED`](/errors/session-expired/) | 401 | yes |
| [`RATE_LIMITED`](/errors/rate-limited/) | 429 | yes |

Any route can also return `SERVICE_UNAVAILABLE` or `INTERNAL_ERROR` (both retryable).

## Related

- Guide: [Inbox and live streams](/guides/inbox-and-streams/)
- [REST API overview](/api/)
