---
title: "List a living doc's encrypted history"
description: "GET /v1/channels/{id}/docs/{name}/history — List a living doc's encrypted history."
kind: endpoint
status: beta
since: "api v1 · server 0.1.0"
operation_id: channels.list_living_doc_history
method: GET
path: "/v1/channels/{id}/docs/{name}/history"
source: generated
---

`GET /v1/channels/{id}/docs/{name}/history`

List a living doc's encrypted history.

**Status:** beta · **Since:** api v1 · **Auth:** Bearer device session · **Envelope protocol versions:** not signed · **CLI:** none

## Request

### Path parameters

- `id` (string, required) — channel ID (`chn_…`)
- `name` (string, required) — living-doc name (`[a-zA-Z0-9._/-]{1,128}`, no `..`)

### Query parameters

Query string type: `LivingDocHistoryQuery`.

### Headers

- `Authorization: Bearer bba_sess_<64 hex>` — a device session; see [Authentication](/api/conventions/auth/).

## Response

`200 OK` — JSON body type `Vec<LivingDocViewDto>`.

## Errors

Every error uses the [error envelope](/api/conventions/errors/). This route can return:

| Code | HTTP | Retryable |
|---|---:|:---:|
| [`INVALID_ID_PREFIX`](/errors/invalid-id-prefix/) | 400 | no |
| [`UNAUTHORIZED`](/errors/unauthorized/) | 401 | no |
| [`SESSION_EXPIRED`](/errors/session-expired/) | 401 | yes |
| [`NOT_FOUND`](/errors/not-found/) | 404 | no |

Any route can also return `SERVICE_UNAVAILABLE` or `INTERNAL_ERROR` (both retryable).

## Related

- Guide: [Private channels and living docs](/guides/channels-and-living-docs/)
- [REST API overview](/api/)
