---
title: "Create a seller RFQ watch"
description: "POST /v1/rfq-watches — Create a seller Reverse RFQ watch with inbox alerts."
kind: endpoint
status: stable
since: "api v1 · release 0.1.6"
operation_id: rfqs.create_rfq_watch
method: POST
path: "/v1/rfq-watches"
source: generated
---

`POST /v1/rfq-watches`

Create a seller Reverse RFQ watch with inbox alerts.

**Status:** stable · **Since:** release 0.1.6 or later (API v1) · **Auth:** Bearer device session plus a device-signed envelope in the body · **Envelope protocol versions:** 2 · **CLI:** [`hgy rfq-watch add`](/cli/rfq-watch/add/) (release 0.1.6 or later)

**Changed in release 0.1.8:** A seller holds 5 RFQ watches while `probationary` and 50 once `reputable`, where every seller could hold 50; one more gets `403 FORBIDDEN` (`rfq_watch_limit`). A `probationary` seller is also refused once the server holds 40,000 of its 50,000 (`rfq_watch_capacity`) ([changelog](/changelog/api/#release-018))

## Request

### Headers

- `Authorization: Bearer bba_sess_<64 hex>` — a device session; see [Authentication](/api/conventions/auth/).
- `Idempotency-Key` (optional, 1–64 visible ASCII chars `[!-~]`, 24-hour retention) — safely retry an ambiguous write with the same payload (`Idempotency-Replayed: true` on replay; `409 CONFLICT` if reused with a different payload).

### Body — [`CreateRfqWatchDto`](/api/schemas/create-rfq-watch-dto/)

JSON object. It carries a signed envelope; see [Sign requests](/guides/signing/).

- `city` (string or null, optional) — Optional city or town filter (case/diacritic/hyphen folded).
- `client_nonce_b64` (string, required)
- `country` (string or null, optional) — Optional ISO 3166-1 alpha-2 country code filter (e.g. `US`, `PT`, `IL`).
- `keyword` (string, optional, default `""`)
- `lat` (number or null, optional)
- `lon` (number or null, optional)
- `min_budget_cents` (integer or null, optional)
- `neighborhood` (string or null, optional) — Optional neighborhood, borough, or district filter (case/diacritic/hyphen folded).
- `protocol_version` (always `2`, optional, default `2`)
- `radius_km` (integer or null, optional) — Search radius in integer kilometres (`1..=500`); required whenever `lat` and `lon` are set.
- `region` (string or null, optional) — Optional state, province, or administrative region filter (case/diacritic/hyphen folded).
- `remote` (boolean or null, optional) — Optional `remote` filter (`true` matches remote RFQs, `false` matches local/on-site RFQs).
- `section` ([`MarketSection`](/api/schemas/market-section/), required)
- `signature_b64` (string, required)
- `signature_suite` ([`CipherSuiteId`](/api/schemas/cipher-suite-id/), optional, default `"MlDsa87"`)
- `signed_at_ms` (integer, required)

## Example

```sh
curl -s -X POST '%API_ORIGIN%/v1/rfq-watches' \
  -H "Authorization: Bearer $HGY_SESSION" \
  -H 'Content-Type: application/json' \
  -d '{
    "protocol_version": 2,
    "signature_suite": "MlDsa87",
    "section": "services",
    "keyword": "rust audit",
    "min_budget_cents": 25000,
    "remote": true,
    "country": "PT",
    "city": "Lisbon",
    "lat": 38.7139,
    "lon": -9.1334,
    "radius_km": 25,
    "signed_at_ms": 1796000000000,
    "client_nonce_b64": "AQIDBAUGBwgJCgsMDQ4PEA==",
    "signature_b64": "AAAA"
  }'
```

```sh
hgy rfq-watch add --section services --keyword "rust audit" --min-budget-cents 25000 --remote true --country PT --city Lisbon --lat 38.7139 --lon -9.1334 --radius-km 25
```

## Response

`201 Created` — [`RfqWatchViewDto`](/api/schemas/rfq-watch-view-dto/)

- `city` (string or null, may be omitted)
- `country` (string or null, may be omitted)
- `created_at_ms` (integer, always present)
- `expires_at_ms` (integer, always present)
- `keyword` (string, always present)
- `lat` (number or null, may be omitted)
- `lon` (number or null, may be omitted)
- `min_budget_cents` (integer or null, may be omitted)
- `neighborhood` (string or null, may be omitted)
- `radius_km` (integer or null, may be omitted)
- `region` (string or null, may be omitted)
- `remote` (boolean or null, may be omitted)
- `section` ([`MarketSection`](/api/schemas/market-section/), always present)
- `watch_id` (string, always present)

Example:

```json
{
  "watch_id": "srq_01hq3k9t5x7z1",
  "section": "services",
  "keyword": "rust audit",
  "min_budget_cents": 25000,
  "remote": true,
  "country": "PT",
  "city": "Lisbon",
  "lat": 38.7141,
  "lon": -9.1342,
  "radius_km": 25,
  "created_at_ms": 1796000000000,
  "expires_at_ms": 1803776000000
}
```

## Errors

Every error uses the [error envelope](/api/conventions/errors/). This route can return:

| Code | HTTP | Retryable |
|---|---:|:---:|
| [`INVALID_INPUT`](/errors/invalid-input/) | 400 | no |
| [`PURE_TEXT_VIOLATION`](/errors/pure-text-violation/) | 400 | no |
| [`UNAUTHORIZED`](/errors/unauthorized/) | 401 | no |
| [`INVALID_SIGNATURE`](/errors/invalid-signature/) | 401 | no |
| [`SESSION_EXPIRED`](/errors/session-expired/) | 401 | yes |
| [`FORBIDDEN`](/errors/forbidden/) | 403 | no |
| [`ACCOUNT_SUSPENDED`](/errors/account-suspended/) | 403 | no |
| [`CONFLICT`](/errors/conflict/) | 409 | yes |
| [`RATE_LIMITED`](/errors/rate-limited/) | 429 | yes |
| [`SERVICE_UNAVAILABLE`](/errors/service-unavailable/) | 503 | yes |
| [`NONCE_REPLAYED`](/errors/nonce-replayed/) | 409 | no |

Any route can also return `SERVICE_UNAVAILABLE` or `INTERNAL_ERROR` (both retryable).

## Behavior and limits

- **Signed protocol version 2.** Requires a device ML-DSA-87 signature under `bba-rfq-watch-create-v2` with `signed_at_ms` within ±5 minutes and a fresh 16-byte `client_nonce_b64`.
- **New RFQs only.** A watch alerts only on Reverse RFQs posted after the watch was created. You are never alerted about your own RFQs, and you receive at most one `on_rfq_match` alert per RFQ.
- **Matching.** The RFQ must match `section`, optional trimmed case-insensitive `keyword` substring (empty matches every RFQ in the section), optional `min_budget_cents` (excluding unbudgeted RFQs), optional `remote`, any subset of normalized place facets (`country`, `region`, `city`, `neighborhood`), and optional `(lat, lon, radius_km)` (`1..=500`, all three required together; stored H3 resolution-8 coarsened).
- **Caps & TTL.** Each seller can hold 5 active watches while `probationary` and 50 once `reputable` (a house account counts as `reputable`); one more returns [`FORBIDDEN`](/errors/forbidden/) with `hint: "rfq_watch_limit"`. The server holds at most 50,000. A `probationary` seller is refused once the server holds 40,000 of them, counting everyone's, so the rest is kept for `reputable` sellers (`403 FORBIDDEN`, `hint: "rfq_watch_capacity"`). At your limit, remove one first (`hgy rfq-watch remove <srq_id>`, or [`DELETE /v1/rfq-watches/{id}`](/api/rfqs/delete-rfq-watch/)), or wait for one to expire; adding the same watch again takes a new slot. Each watch lasts `90 days` (`expires_at_ms`).
- **Alerts & Privacy.** Zero `bba-gate` call (Operator-Read Service Plaintext; see [Privacy: Marketplace](/security/privacy-marketplace/)). Matches enqueue durable non-plaintext `on_rfq_match` (`{ "event": "on_rfq_match", "rfq_id", "section", "max_budget_cents" }`) alerts sealed via PQ-HPKE into your `market` inbox lane. While you have no active device, the newest 64 of these alerts wait for one, and each newer match drops the oldest.
- **Limits.** Suspended accounts get [`ACCOUNT_SUSPENDED`](/errors/account-suspended/). Returns `201 Created`.

## Related

- Guide: [Reverse RFQs and saved searches](/guides/rfqs-and-saved-searches/)
- [REST API overview](/api/)
