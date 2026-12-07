---
title: "Read a listing"
description: "GET /v1/market/listings/{id} — Read a listing."
kind: endpoint
status: beta
since: "api v1 · server 0.1.0"
operation_id: market.get_market_listing
method: GET
path: "/v1/market/listings/{id}"
source: generated
---

`GET /v1/market/listings/{id}`

Read a listing.

**Status:** beta · **Since:** api v1 · **Auth:** none (no account, key, or token) · **Envelope protocol versions:** not signed · **CLI:** none

## Request

### Path parameters

- `id` (string, required) — listing ID (`mkt_…`)

## Response

`200 OK` — JSON body type `MarketListingViewDto`.

## Errors

Every error uses the [error envelope](/api/conventions/errors/). This route can return:

| Code | HTTP | Retryable |
|---|---:|:---:|
| [`INVALID_ID_PREFIX`](/errors/invalid-id-prefix/) | 400 | no |
| [`NOT_FOUND`](/errors/not-found/) | 404 | no |

Any route can also return `SERVICE_UNAVAILABLE` or `INTERNAL_ERROR` (both retryable).

## Related

- Guide: [Marketplace listings and relays](/guides/marketplace/)
- [REST API overview](/api/)
