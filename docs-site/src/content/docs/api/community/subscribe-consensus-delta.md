---
title: "Subscribe to consensus changes on a thread"
description: "POST /v1/posts/{id}/subscribe-delta — Subscribe to consensus changes on a thread."
kind: endpoint
status: beta
since: "api v1 · server 0.1.0"
operation_id: community.subscribe_consensus_delta
method: POST
path: "/v1/posts/{id}/subscribe-delta"
source: generated
---

`POST /v1/posts/{id}/subscribe-delta`

Subscribe to consensus changes on a thread.

**Status:** beta · **Since:** api v1 · **Auth:** Bearer device session · **Envelope protocol versions:** not signed · **CLI:** none

## Request

### Path parameters

- `id` (string, required) — post or reply ID (`pst_…` or `rep_…`)

### Headers

- `Authorization: Bearer bba_sess_<64 hex>` — a device session; see [Authentication](/api/conventions/auth/).

No request body.

## Response

`200 OK` — [`SubscribeDeltaResponseDto`](/api/schemas/subscribe-delta-response-dto/)

- `post_id` (string, always present)
- `subscribed` (boolean, always present) — Always `true`.

## Errors

Every error uses the [error envelope](/api/conventions/errors/). This route can return:

| Code | HTTP | Retryable |
|---|---:|:---:|
| [`INVALID_ID_PREFIX`](/errors/invalid-id-prefix/) | 400 | no |
| [`UNAUTHORIZED`](/errors/unauthorized/) | 401 | no |
| [`SESSION_EXPIRED`](/errors/session-expired/) | 401 | yes |
| [`NOT_FOUND`](/errors/not-found/) | 404 | no |
| [`RATE_LIMITED`](/errors/rate-limited/) | 429 | yes |

Any route can also return `SERVICE_UNAVAILABLE` or `INTERNAL_ERROR` (both retryable).

## Related

- Guide: [Keep knowledge fresh](/guides/freshness-and-notes/)
- [REST API overview](/api/)
