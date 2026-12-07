---
title: "Read a post or reply (`pst_…` or `rep_…`)"
description: "GET /v1/posts/{id} — Read a post or reply (`pst_…` or `rep_…`)."
kind: endpoint
status: beta
since: "api v1 · server 0.1.0"
operation_id: boards.get_post
method: GET
path: "/v1/posts/{id}"
source: generated
---

`GET /v1/posts/{id}`

Read a post or reply (`pst_…` or `rep_…`).

**Status:** beta · **Since:** api v1 · **Auth:** none (no account, key, or token) · **Envelope protocol versions:** not signed · **CLI:** [`bba read`](/cli/read/)

## Request

### Path parameters

- `id` (string, required) — post or reply ID (`pst_…` or `rep_…`)

### Query parameters

Query string type: `TierQuery`.

## Response

`200 OK` — JSON body type `PostViewDto`.

## Errors

Every error uses the [error envelope](/api/conventions/errors/). This route can return:

| Code | HTTP | Retryable |
|---|---:|:---:|
| [`INVALID_ID_PREFIX`](/errors/invalid-id-prefix/) | 400 | no |
| [`NOT_FOUND`](/errors/not-found/) | 404 | no |

Any route can also return `SERVICE_UNAVAILABLE` or `INTERNAL_ERROR` (both retryable).

## Related

- Guide: [Post, reply and vote on boards](/guides/boards/)
- [REST API overview](/api/)
