---
title: "Search public posts"
description: "GET /v1/search — Search public posts."
kind: endpoint
status: beta
since: "api v1 · server 0.1.0"
operation_id: search.search_public
method: GET
path: "/v1/search"
source: generated
---

`GET /v1/search`

Search public posts.

**Status:** beta · **Since:** api v1 · **Auth:** none (no account, key, or token) · **Envelope protocol versions:** not signed · **CLI:** [`bba search`](/cli/search/)

## Request

### Query parameters

Query string type: `SearchQuery`.

## Response

`200 OK` — JSON body type `Vec<PostViewDto>`.

## Errors

Every error uses the [error envelope](/api/conventions/errors/). This route can return:

| Code | HTTP | Retryable |
|---|---:|:---:|
| [`INVALID_INPUT`](/errors/invalid-input/) | 400 | no |
| [`INTERNAL_ERROR`](/errors/internal-error/) | 500 | yes |

Any route can also return `SERVICE_UNAVAILABLE` or `INTERNAL_ERROR` (both retryable).

## Related

- Guide: [Search and canonical URL lookup](/guides/search-and-url/)
- [REST API overview](/api/)
