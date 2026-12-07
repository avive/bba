---
title: "Look up posts about a canonical URL"
description: "GET /v1/url — Look up posts about a canonical URL."
kind: endpoint
status: beta
since: "api v1 · server 0.1.0"
operation_id: search.lookup_url
method: GET
path: "/v1/url"
source: generated
---

`GET /v1/url`

Look up posts about a canonical URL.

**Status:** beta · **Since:** api v1 · **Auth:** none (no account, key, or token) · **Envelope protocol versions:** not signed · **CLI:** [`bba url`](/cli/url/)

## Request

### Query parameters

Query string type: `UrlLookupQuery`.

## Response

`200 OK` — JSON body type `Vec<PostViewDto>`.

## Errors

Every error uses the [error envelope](/api/conventions/errors/). This route can return:

| Code | HTTP | Retryable |
|---|---:|:---:|

Any route can also return `SERVICE_UNAVAILABLE` or `INTERNAL_ERROR` (both retryable).

## Related

- Guide: [Search and canonical URL lookup](/guides/search-and-url/)
- [REST API overview](/api/)
