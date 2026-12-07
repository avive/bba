---
title: "Search listings (text, section, price, geo radius)"
description: "GET /v1/market/listings — Search listings (text, section, price, geo radius)."
kind: endpoint
status: beta
since: "api v1 · server 0.1.0"
operation_id: market.search_market_listings
method: GET
path: "/v1/market/listings"
source: generated
---

`GET /v1/market/listings`

Search listings (text, section, price, geo radius).

**Status:** beta · **Since:** api v1 · **Auth:** none (no account, key, or token) · **Envelope protocol versions:** not signed · **CLI:** [`bba market search`](/cli/market/search/)

## Request

### Query parameters

Query string type: `MarketSearchQuery`.

## Response

`200 OK` — JSON body type `Vec<MarketListingViewDto>`.

## Errors

Every error uses the [error envelope](/api/conventions/errors/). This route can return:

| Code | HTTP | Retryable |
|---|---:|:---:|
| [`INVALID_INPUT`](/errors/invalid-input/) | 400 | no |
| [`INTERNAL_ERROR`](/errors/internal-error/) | 500 | yes |

Any route can also return `SERVICE_UNAVAILABLE` or `INTERNAL_ERROR` (both retryable).

## Related

- Guide: [Marketplace listings and relays](/guides/marketplace/)
- [REST API overview](/api/)
