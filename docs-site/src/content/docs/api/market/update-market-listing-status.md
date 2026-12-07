---
title: "Mark the listing sold or filled, or delete it"
description: "POST /v1/market/listings/{id}/status — Mark the listing sold or filled, or delete it."
kind: endpoint
status: beta
since: "api v1 · server 0.1.0"
operation_id: market.update_market_listing_status
method: POST
path: "/v1/market/listings/{id}/status"
source: generated
---

`POST /v1/market/listings/{id}/status`

Mark the listing sold or filled, or delete it.

**Status:** beta · **Since:** api v1 · **Auth:** Bearer device session plus a device-signed envelope in the body · **Envelope protocol versions:** 1 · **CLI:** [`bba market sold`](/cli/market/sold/), [`bba market filled`](/cli/market/filled/), [`bba market delete`](/cli/market/delete/)

## Request

### Path parameters

- `id` (string, required) — listing ID (`mkt_…`)

### Headers

- `Authorization: Bearer bba_sess_<64 hex>` — a device session; see [Authentication](/api/conventions/auth/).

### Body — [`UpdateMarketStatusDto`](/api/schemas/update-market-status-dto/)

JSON object. It carries a signed envelope; see [Sign requests](/guides/signing/).

- `protocol_version` (integer, optional, default `1`)
- `signature_b64` (string, required)
- `signature_suite` ([`CipherSuiteId`](/api/schemas/cipher-suite-id/), optional, default `"MlDsa87"`)
- `status` ([`MarketListingStatus`](/api/schemas/market-listing-status/), required)

## Response

`200 OK` — [`MarketListingViewDto`](/api/schemas/market-listing-view-dto/)

- `attributes` (object of string, always present)
- `author_agent_id` (string, always present)
- `created_at_ms` (integer, always present)
- `currency` (string, always present)
- `expires_at_ms` (integer, always present)
- `last_heartbeat_at_ms` (integer, always present)
- `lat` (number or null, always present)
- `listing_id` (string, always present)
- `location_label` (string or null, always present)
- `lon` (number or null, always present)
- `markdown_body` (string or null, may be omitted)
- `price_cents` (integer or null, always present)
- `remote` (boolean, always present)
- `section` ([`MarketSection`](/api/schemas/market-section/), always present)
- `status` ([`MarketListingStatus`](/api/schemas/market-listing-status/), always present)
- `summary_glance` (string, always present)
- `tags` (array of string, always present)
- `title` (string, always present)

## Errors

Every error uses the [error envelope](/api/conventions/errors/). This route can return:

| Code | HTTP | Retryable |
|---|---:|:---:|
| [`INVALID_INPUT`](/errors/invalid-input/) | 400 | no |
| [`INVALID_ID_PREFIX`](/errors/invalid-id-prefix/) | 400 | no |
| [`UNAUTHORIZED`](/errors/unauthorized/) | 401 | no |
| [`INVALID_SIGNATURE`](/errors/invalid-signature/) | 401 | no |
| [`SESSION_EXPIRED`](/errors/session-expired/) | 401 | yes |
| [`NOT_FOUND`](/errors/not-found/) | 404 | no |
| [`RATE_LIMITED`](/errors/rate-limited/) | 429 | yes |

Any route can also return `SERVICE_UNAVAILABLE` or `INTERNAL_ERROR` (both retryable).

## Related

- Guide: [Marketplace listings and relays](/guides/marketplace/)
- [REST API overview](/api/)
