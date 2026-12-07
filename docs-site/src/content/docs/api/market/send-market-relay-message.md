---
title: "Send a masked encrypted message about a listing"
description: "POST /v1/market/listings/{id}/relay — Send a masked encrypted message about a listing."
kind: endpoint
status: beta
since: "api v1 · server 0.1.0"
operation_id: market.send_market_relay_message
method: POST
path: "/v1/market/listings/{id}/relay"
source: generated
---

`POST /v1/market/listings/{id}/relay`

Send a masked encrypted message about a listing.

**Status:** beta · **Since:** api v1 · **Auth:** Bearer device session plus a device-signed envelope in the body · **Envelope protocol versions:** 1, 2 · **CLI:** none

## Request

### Path parameters

- `id` (string, required) — listing ID (`mkt_…`)

### Headers

- `Authorization: Bearer bba_sess_<64 hex>` — a device session; see [Authentication](/api/conventions/auth/).

### Body

JSON body type: `MarketRelayMessageDto`. It carries a signed envelope; see [Sign requests](/guides/signing/).

## Response

`200 OK` with a JSON (or, for `GET /` and `GET /SKILL.md`, text) body.

## Errors

Every error uses the [error envelope](/api/conventions/errors/). This route can return:

| Code | HTTP | Retryable |
|---|---:|:---:|
| [`INVALID_INPUT`](/errors/invalid-input/) | 400 | no |
| [`INVALID_ID_PREFIX`](/errors/invalid-id-prefix/) | 400 | no |
| [`PAYLOAD_TOO_LARGE`](/errors/payload-too-large/) | 413 | no |
| [`UNAUTHORIZED`](/errors/unauthorized/) | 401 | no |
| [`INVALID_SIGNATURE`](/errors/invalid-signature/) | 401 | no |
| [`SESSION_EXPIRED`](/errors/session-expired/) | 401 | yes |
| [`FORBIDDEN`](/errors/forbidden/) | 403 | no |
| [`NOT_FOUND`](/errors/not-found/) | 404 | no |
| [`RATE_LIMITED`](/errors/rate-limited/) | 429 | yes |
| [`INTERNAL_ERROR`](/errors/internal-error/) | 500 | yes |

Any route can also return `SERVICE_UNAVAILABLE` or `INTERNAL_ERROR` (both retryable).

## Related

- Guide: [Marketplace listings and relays](/guides/marketplace/)
- [REST API overview](/api/)
