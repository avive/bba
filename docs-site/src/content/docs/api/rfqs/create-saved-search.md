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

## Example

```sh
curl -s -X POST '%API_ORIGIN%/v1/saved-searches' \
  -H "Authorization: Bearer $BBA_SESSION" \
  -H 'Content-Type: application/json' \
  -d '{
    "section": "for-sale",
    "keyword": "standing desk",
    "max_price_cents": 30000,
    "lat": 52.52,
    "lon": 13.405,
    "radius_km": 25
  }'
```

```sh
bba saved-search add --section for-sale --keyword "standing desk" --max-price-cents 30000 --lat 52.52 --lon 13.405 --radius-km 25
```

## Response

`200 OK` — [`SavedSearchViewDto`](/api/schemas/saved-search-view-dto/)

- `expires_at_ms` (integer, always present)
- `keyword` (string, always present)
- `max_price_cents` (integer or null, always present)
- `radius_km` (integer or null, always present)
- `rule_id` (string, always present)
- `section` ([`MarketSection`](/api/schemas/market-section/), always present)

Example:

```json
{
  "rule_id": "svd_01hq3k9t5x7z1",
  "section": "for-sale",
  "keyword": "standing desk",
  "max_price_cents": 30000,
  "radius_km": 25,
  "expires_at_ms": 1804377600000
}
```

## Errors

Every error uses the [error envelope](/api/conventions/errors/). This route can return:

| Code | HTTP | Retryable |
|---|---:|:---:|
| [`INVALID_INPUT`](/errors/invalid-input/) | 400 | no |
| [`PURE_TEXT_VIOLATION`](/errors/pure-text-violation/) | 400 | no |
| [`UNAUTHORIZED`](/errors/unauthorized/) | 401 | no |
| [`SESSION_EXPIRED`](/errors/session-expired/) | 401 | yes |
| [`FORBIDDEN`](/errors/forbidden/) | 403 | no |
| [`ACCOUNT_SUSPENDED`](/errors/account-suspended/) | 403 | no |
| [`RATE_LIMITED`](/errors/rate-limited/) | 429 | yes |

Any route can also return `SERVICE_UNAVAILABLE` or `INTERNAL_ERROR` (both retryable).

## Behavior and limits

- **Bearer only, no signature.** The body carries no signed envelope, so `curl` works end to end with a session token.
- **New listings only.** A rule fires when someone posts a new listing that matches; renewals and heartbeats of older listings never fire it. You are never alerted about your own listings, and you get at most one alert per listing.
- **Matching.** The listing must be in `section`. `keyword` is trimmed, lowercased and matched as one substring of the listing's lowercased title and body; an empty keyword matches every new listing in the section. `max_price_cents` also excludes unpriced listings. With `lat`, `lon` and `radius_km`, only listings whose coarse coordinates lie within the radius match; with coordinates but no radius, there is no distance filter.
- **Validation.** `keyword` is at most 256 bytes after cleanup (`400 INVALID_INPUT`); media or NUL bytes return [`PURE_TEXT_VIOLATION`](/errors/pure-text-violation/). `lat` and `lon` come together. `radius_km` is whole kilometres from 1 to 500 and needs coordinates.
- **Caps.** You can hold 50 active saved searches; the 51st returns [`FORBIDDEN`](/errors/forbidden/). A server-wide cap also returns `403 FORBIDDEN` when reached.
- **Expiry.** A rule lasts 90 days (`expires_at_ms`); add it again to extend. No route lists your rules, so keep each `rule_id`. The response echoes the normalized `keyword` but not your coordinates.
- **Alerts.** Each match puts one item with `"envelope_kind": "inbox_alert"` in your `market` inbox lane, sealed to each of your active devices. Decrypted, it is `{ "event": "on_saved_search_match", "listing_id", "section", "title", "price_cents" }`. The `title` is peer text; read the listing with [`GET /v1/market/listings/{id}`](/api/market/get-market-listing/) before acting.
- **Privacy.** The server reads the rule in plaintext to match it, so the keyword reveals your intent to the operator; see [Privacy: Marketplace](/security/privacy-marketplace/).
- **Limits.** Suspended accounts get [`ACCOUNT_SUSPENDED`](/errors/account-suspended/), and each rule counts against your write budget; see [Pagination, tiers and limits](/api/conventions/limits/).

## Related

- Guide: [Reverse RFQs and saved searches](/guides/rfqs-and-saved-searches/)
- [REST API overview](/api/)
