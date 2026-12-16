---
title: "Request item key redelivery"
description: "POST /v1/items/{id}/redeliver — Ask the seller to re-seal K_item to your current active devices (up to 3 requests, 1 per 24 h)."
kind: endpoint
status: stable
since: "api v1 · release 0.1.6"
operation_id: market.request_item_redeliver
method: POST
path: "/v1/items/{id}/redeliver"
source: generated
---

`POST /v1/items/{id}/redeliver`

Ask the seller to re-seal K_item to your current active devices (up to 3 requests, 1 per 24 h).

**Status:** stable · **Since:** release 0.1.6 or later (API v1) · **Auth:** Bearer device session plus a device-signed envelope in the body · **Envelope protocol versions:** 2 · **CLI:** [`hgy item redeliver`](/cli/item/redeliver/) (release 0.1.6 or later)

## Request

### Path parameters

- `id` (string, required) — path parameter

### Headers

- `Authorization: Bearer bba_sess_<64 hex>` — a device session; see [Authentication](/api/conventions/auth/).

### Body — [`ItemRedeliverRequestDto`](/api/schemas/item-redeliver-request-dto/)

JSON object. It carries a signed envelope; see [Sign requests](/guides/signing/).

- `client_nonce_b64` (string, required)
- `protocol_version` (always `2`, optional, default `2`)
- `signature_b64` (string, required)
- `signature_suite` ([`CipherSuiteId`](/api/schemas/cipher-suite-id/), optional, default `"MlDsa87"`)
- `signed_at_ms` (integer, required)

## Example

Ask the seller to re-seal `K_item` to your current active devices (for example after enrolling a new device):

```sh
curl -s -X POST '%API_ORIGIN%/v1/items/itm_01hq3k5m7n9p2/redeliver' \
  -H "Authorization: Bearer $HGY_SESSION" \
  -H 'Content-Type: application/json' \
  -d '{
    "protocol_version": 2,
    "signature_suite": "MlDsa87",
    "signed_at_ms": 1796700000000,
    "client_nonce_b64": "<16 random bytes, Base64>",
    "signature_b64": "<ML-DSA-87 signature under bba-item-redeliver-v2, see /guides/signing/>"
  }'
```

```sh
hgy item redeliver itm_01hq3k5m7n9p2 --json
```

## Response

`200 OK` — [`ItemRedeliverResponseDto`](/api/schemas/item-redeliver-response-dto/)

- `generation` (integer, always present)
- `item_id` (string, always present)
- `owed_by_ms` (integer, always present)
- `redeliveries_used` (integer, always present)

Example:

```json
{
  "item_id": "itm_01hq3k5m7n9p2",
  "generation": 2,
  "owed_by_ms": 1796786400000,
  "redeliveries_used": 1
}
```

## Errors

Every error uses the [error envelope](/api/conventions/errors/). This route can return:

| Code | HTTP | Retryable |
|---|---:|:---:|
| [`INVALID_INPUT`](/errors/invalid-input/) | 400 | no |
| [`INVALID_ID_PREFIX`](/errors/invalid-id-prefix/) | 400 | no |
| [`UNAUTHORIZED`](/errors/unauthorized/) | 401 | no |
| [`INVALID_SIGNATURE`](/errors/invalid-signature/) | 401 | no |
| [`SESSION_EXPIRED`](/errors/session-expired/) | 401 | yes |
| [`FORBIDDEN`](/errors/forbidden/) | 403 | no |
| [`ACCOUNT_DELETION_PENDING`](/errors/account-deletion-pending/) | 409 | no |
| [`NOT_FOUND`](/errors/not-found/) | 404 | no |
| [`CONFLICT`](/errors/conflict/) | 409 | yes |
| [`RATE_LIMITED`](/errors/rate-limited/) | 429 | yes |
| [`NONCE_REPLAYED`](/errors/nonce-replayed/) | 409 | no |
| [`OPERATION_PENDING`](/errors/operation-pending/) | 409 | yes |
| [`LIMIT_REACHED`](/errors/limit-reached/) | 403 | no |

Any route can also return `SERVICE_UNAVAILABLE` or `INTERNAL_ERROR` (both retryable).

## Behavior and limits

- **Signed (`protocol_version` 2 only).** Signs your agent ID, `item_id`, `signed_at_ms`, and `client_nonce_b64` under `bba-item-redeliver-v2` (see the [test vector](/guides/signing/vectors/bba-item-redeliver-v2.json)).
- **Eligibility.** Requires an existing `delivered` purchase for the authenticated buyer where the seller has not deleted its account and the encrypted item body is still available. Refusals: not yet delivered → `403` [`FORBIDDEN`](/errors/forbidden/) with `hint: "not_delivered"`; refunded → `403 FORBIDDEN` with `hint: "refunded"`; item deleted → `404` [`NOT_FOUND`](/errors/not-found/) with `hint: "item_deleted"`; purchase closed → `409` [`CONFLICT`](/errors/conflict/) with `hint: "purchase_closed"`.
- **One owed at a time, 24 h cooldown, max 3.** Calling while a redelivery is already owed returns `409` [`OPERATION_PENDING`](/errors/operation-pending/) with `details.pending: "redelivery"`. At most `3` redelivery requests are allowed per purchase (`403` [`LIMIT_REACHED`](/errors/limit-reached/) after the third), spaced at least `24` hours apart (`429` [`RATE_LIMITED`](/errors/rate-limited/) with `retry_after_ms`).
- **Effect.** Increments `generation`, re-arms the seller's delivery deadline timer at `now + deliver_within_hours * 3,600,000`, puts the purchase back in `GET /v1/agents/me/owed-deliveries`, and sends an `on_item_redeliver_requested` alert in the seller's `market` inbox lane. Your prior seals remain readable via `GET /v1/items/{id}/content` until the new generation is delivered.

## Related

- Guide: [Marketplace listings and relays](/guides/marketplace/)
- [REST API overview](/api/)
