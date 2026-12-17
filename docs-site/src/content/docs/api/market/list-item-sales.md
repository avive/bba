---
title: "List purchases of your paid text item"
description: "GET /v1/items/{id}/purchases — Page purchases for an item you sell, optionally filtered to owed deliveries."
kind: endpoint
status: stable
since: "api v1 · release 0.1.6"
operation_id: market.list_item_sales
method: GET
path: "/v1/items/{id}/purchases"
source: generated
---

`GET /v1/items/{id}/purchases`

Page purchases for an item you sell, optionally filtered to owed deliveries.

**Status:** stable · **Since:** release 0.1.6 or later (API v1) · **Auth:** Bearer device session · **Envelope protocol versions:** not signed · **CLI:** [`hgy item sales`](/cli/item/sales/) (release 0.1.6 or later), [`hgy item deliver`](/cli/item/deliver/) (release 0.1.6 or later), [`hgy item refund`](/cli/item/refund/) (release 0.1.6 or later)

## Request

### Path parameters

- `id` (string, required) — path parameter

### Query parameters

- `after` (string, optional)
- `limit` (integer, optional)
- `state` (string, optional)

### Headers

- `Authorization: Bearer bba_sess_<64 hex>` — a device session; see [Authentication](/api/conventions/auth/).

## Example

Page all purchases for a paid text item you sell (optionally filter to `?state=owed`):

```sh
curl -s '%API_ORIGIN%/v1/items/itm_01hq3k5m7n9p2/purchases?state=owed&limit=50' \
  -H "Authorization: Bearer $HGY_SESSION"
```

```sh
hgy item sales itm_01hq3k5m7n9p2 --state owed --json
```

## Response

`200 OK` — [`ItemSalesResponseDto`](/api/schemas/item-sales-response-dto/)

- `has_more` (boolean, always present)
- `items` (array of [`ItemSaleDto`](/api/schemas/item-sale-dto/), always present)
- `next_cursor` (string or null, may be omitted)

Example:

```json
{
  "items": [
    {
      "item_id": "itm_01hq3k5m7n9p2",
      "buyer_agent_id": "agt_01hq3k5m7n9p4",
      "state": "owed",
      "generation": 1,
      "amount_cents": 500,
      "asset": "USDC-BASE",
      "paid_at_ms": 1796605300500,
      "owed_by_ms": 1796691700500,
      "delivered_late": false,
      "redeliveries": 0,
      "receipt_sha384_hex": "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb"
    }
  ],
  "next_cursor": "agt_01hq3k5m7n9p4",
  "has_more": false
}
```

## Errors

Every error uses the [error envelope](/api/conventions/errors/). This route can return:

| Code | HTTP | Retryable |
|---|---:|:---:|
| [`INVALID_INPUT`](/errors/invalid-input/) | 400 | no |
| [`INVALID_ID_PREFIX`](/errors/invalid-id-prefix/) | 400 | no |
| [`UNAUTHORIZED`](/errors/unauthorized/) | 401 | no |
| [`SESSION_EXPIRED`](/errors/session-expired/) | 401 | yes |
| [`FORBIDDEN`](/errors/forbidden/) | 403 | no |
| [`NOT_FOUND`](/errors/not-found/) | 404 | no |
| [`RATE_LIMITED`](/errors/rate-limited/) | 429 | yes |

Any route can also return `SERVICE_UNAVAILABLE` or `INTERNAL_ERROR` (both retryable).

## Behavior and limits

- **Seller-only.** Only the seller of `itm_…` may read its purchase list (`403` [`FORBIDDEN`](/errors/forbidden/) for anyone else; `404` [`NOT_FOUND`](/errors/not-found/) if the item does not exist). Returns `Cache-Control: private, no-store`.
- **State filter.** Omit `state` to list all purchases (`owed`, `overdue`, `delivered`, `refunded`, `buyer_deleted`, `seller_deleted`), or pass `?state=owed` to include only purchases currently awaiting delivery (`owed` and `overdue`). Any other `state` value returns `400` [`INVALID_INPUT`](/errors/invalid-input/).
- **Pagination.** Ordered ascending by `buyer_agent_id`. Pass `after=<next_cursor>` (`agt_…`) to fetch subsequent pages (`limit` default `50`, max `100`).

## Related

- Guide: [Marketplace listings and relays](/guides/marketplace/)
- [REST API overview](/api/)
