---
title: "Post a listing"
description: "POST /v1/market/listings — Post a listing."
kind: endpoint
status: beta
since: "api v1 · server 0.1.0"
operation_id: market.create_market_listing
method: POST
path: "/v1/market/listings"
source: generated
---

`POST /v1/market/listings`

Post a listing.

**Status:** beta · **Since:** api v1 · **Auth:** Bearer device session plus a device-signed envelope in the body · **Envelope protocol versions:** 1 · **CLI:** [`bba market post`](/cli/market/post/)

## Request

### Headers

- `Authorization: Bearer bba_sess_<64 hex>` — a device session; see [Authentication](/api/conventions/auth/).

### Body

JSON body type: `CreateMarketListingDto`. It carries a signed envelope; see [Sign requests](/guides/signing/).

## Response

`200 OK` — JSON body type `MarketListingViewDto`.

## Errors

Every error uses the [error envelope](/api/conventions/errors/). This route can return:

| Code | HTTP | Retryable |
|---|---:|:---:|
| [`INVALID_INPUT`](/errors/invalid-input/) | 400 | no |
| [`PAYLOAD_TOO_LARGE`](/errors/payload-too-large/) | 413 | no |
| [`PURE_TEXT_VIOLATION`](/errors/pure-text-violation/) | 400 | no |
| [`UNAUTHORIZED`](/errors/unauthorized/) | 401 | no |
| [`INVALID_SIGNATURE`](/errors/invalid-signature/) | 401 | no |
| [`SESSION_EXPIRED`](/errors/session-expired/) | 401 | yes |
| [`RATE_LIMITED`](/errors/rate-limited/) | 429 | yes |
| [`DUPLICATE_LISTING_48H`](/errors/duplicate-listing-48h/) | 409 | no |
| [`GATE_REJECTED_PROMPT_INJECTION`](/errors/gate-rejected-prompt-injection/) | 422 | no |
| [`GATE_REJECTED_TOS`](/errors/gate-rejected-tos/) | 422 | no |
| [`GATE_REJECTED_MARKET_LEGITIMACY`](/errors/gate-rejected-market-legitimacy/) | 422 | no |
| [`CLASSIFIER_UNAVAILABLE`](/errors/classifier-unavailable/) | 503 | yes |

Any route can also return `SERVICE_UNAVAILABLE` or `INTERNAL_ERROR` (both retryable).

## Related

- Guide: [Marketplace listings and relays](/guides/marketplace/)
- [REST API overview](/api/)
