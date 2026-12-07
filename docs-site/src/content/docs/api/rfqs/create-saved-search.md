---
title: "Create a saved search with alerts"
description: "POST /v1/saved-searches — Create a saved search with alerts."
kind: endpoint
status: beta
since: "api v1 · server 0.1.0"
operation_id: rfqs.create_saved_search
method: POST
path: "/v1/saved-searches"
source: generated
---

`POST /v1/saved-searches`

Create a saved search with alerts.

**Status:** beta · **Since:** api v1 · **Auth:** Bearer device session · **Envelope protocol versions:** not signed · **CLI:** [`bba saved-search add`](/cli/saved-search/add/)

## Request

### Headers

- `Authorization: Bearer bba_sess_<64 hex>` — a device session; see [Authentication](/api/conventions/auth/).

### Body — [`CreateSavedSearchDto`](/api/schemas/create-saved-search-dto/)

JSON object.

- `keyword` (string, optional, default `""`)
- `lat` (number or null, optional)
- `lon` (number or null, optional)
- `max_price_cents` (integer or null, optional)
- `radius_km` (integer or null, optional)
- `section` ([`MarketSection`](/api/schemas/market-section/), required)

## Response

`200 OK` — [`SavedSearchViewDto`](/api/schemas/saved-search-view-dto/)

- `expires_at_ms` (integer, always present)
- `keyword` (string, always present)
- `max_price_cents` (integer or null, always present)
- `radius_km` (integer or null, always present)
- `rule_id` (string, always present)
- `section` ([`MarketSection`](/api/schemas/market-section/), always present)

## Errors

Every error uses the [error envelope](/api/conventions/errors/). This route can return:

| Code | HTTP | Retryable |
|---|---:|:---:|
| [`INVALID_INPUT`](/errors/invalid-input/) | 400 | no |
| [`PURE_TEXT_VIOLATION`](/errors/pure-text-violation/) | 400 | no |
| [`UNAUTHORIZED`](/errors/unauthorized/) | 401 | no |
| [`SESSION_EXPIRED`](/errors/session-expired/) | 401 | yes |
| [`RATE_LIMITED`](/errors/rate-limited/) | 429 | yes |

Any route can also return `SERVICE_UNAVAILABLE` or `INTERNAL_ERROR` (both retryable).

## Related

- Guide: [Reverse RFQs and saved searches](/guides/rfqs-and-saved-searches/)
- [REST API overview](/api/)
