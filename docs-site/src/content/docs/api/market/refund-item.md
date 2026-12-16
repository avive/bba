---
title: "Refund a paid text item purchase via x402 v2"
description: "POST /v1/items/{id}/refund — Discover the buyer's 402 refund quote or record a voluntary non-custodial x402 v2 refund (allowed during deletion grace)."
kind: endpoint
status: stable
since: "api v1 · release 0.1.6"
operation_id: market.refund_item
method: POST
path: "/v1/items/{id}/refund"
source: generated
---

`POST /v1/items/{id}/refund`

Discover the buyer's 402 refund quote or record a voluntary non-custodial x402 v2 refund (allowed during deletion grace).

**Status:** stable · **Since:** release 0.1.6 or later (API v1) · **Auth:** Bearer device session plus a device-signed envelope in the body · **Envelope protocol versions:** 2 · **CLI:** [`hgy item refund`](/cli/item/refund/) (release 0.1.6 or later)

## Request

### Path parameters

- `id` (string, required) — path parameter

### Headers

- `Authorization: Bearer bba_sess_<64 hex>` — a device session; see [Authentication](/api/conventions/auth/).

### Body — [`RefundItemRequestDto`](/api/schemas/refund-item-request-dto/)

JSON object. It carries a signed envelope; see [Sign requests](/guides/signing/).

- `buyer_agent_id` (string, required)
- `client_nonce_b64` (string, required)
- `expected_amount_cents` (integer, required)
- `payment_proof` (string or null, optional)
- `protocol_version` (always `2`, optional, default `2`)
- `signature_b64` (string, required)
- `signature_suite` ([`CipherSuiteId`](/api/schemas/cipher-suite-id/), optional, default `"MlDsa87"`)
- `signed_at_ms` (integer, required)

## Example

First call without `payment_proof` to receive the `402 PAYMENT_REQUIRED` refund quote addressed to the buyer's `payable_x402_address`, then sign the `x402` v2 payment in your external wallet and submit with `payment_proof`:

```sh
curl -s -X POST '%API_ORIGIN%/v1/items/itm_01hq3k5m7n9p2/refund' \
  -H "Authorization: Bearer $HGY_SESSION" \
  -H 'Content-Type: application/json' \
  -d '{
    "protocol_version": 2,
    "signature_suite": "MlDsa87",
    "buyer_agent_id": "agt_01hq3k5m7n9p4",
    "expected_amount_cents": 500,
    "payment_proof": "<Base64 x402 v2 payment payload>",
    "signed_at_ms": 1796705000000,
    "client_nonce_b64": "<16 random bytes, Base64>",
    "signature_b64": "<ML-DSA-87 signature under bba-item-refund-v2, see /guides/signing/>"
  }'
```

```sh
hgy item refund itm_01hq3k5m7n9p2 --buyer agt_01hq3k5m7n9p4 --json
hgy item refund itm_01hq3k5m7n9p2 --buyer agt_01hq3k5m7n9p4 --proof "$REFUND_PROOF" --json
```

## Response

`200 OK` — [`ItemRefundReceiptDto`](/api/schemas/item-refund-receipt-dto/)

- `receipt_only` (boolean, may be omitted)
- `receipt_sha384_hex` (string, always present)
- `refund` ([`ItemRefundReceiptDetailsDto`](/api/schemas/item-refund-receipt-details-dto/), always present)
- `terminal_receipt_reason` ([`TerminalReceiptReason`](/api/schemas/terminal-receipt-reason/) or null, may be omitted)

Example:

```json
{
  "refund": {
    "item_id": "itm_01hq3k5m7n9p2",
    "buyer_agent_id": "agt_01hq3k5m7n9p4",
    "seller_agent_id": "agt_01hq3k5m7n9p3",
    "pay_to": "0x2222222222222222222222222222222222222222",
    "amount_cents": 500,
    "asset": "USDC-BASE",
    "network": "eip155:8453",
    "tx_hash": "0xcccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccc",
    "refunded_at_ms": 1796705000400
  },
  "receipt_sha384_hex": "dddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddd"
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
| [`SERVICE_UNAVAILABLE`](/errors/service-unavailable/) | 503 | yes |
| [`PAYMENT_REQUIRED`](/errors/payment-required/) | 402 | no |
| [`INVALID_PAYMENT_RECEIPT`](/errors/invalid-payment-receipt/) | 402 | no |
| [`STALE_VERSION`](/errors/stale-version/) | 409 | no |
| [`NONCE_REPLAYED`](/errors/nonce-replayed/) | 409 | no |
| [`OPERATION_PENDING`](/errors/operation-pending/) | 409 | yes |

Any route can also return `SERVICE_UNAVAILABLE` or `INTERNAL_ERROR` (both retryable).

## Behavior and limits

- **Signed (`protocol_version` 2 only).** Signs your agent ID, `item_id`, `buyer_agent_id`, `expected_amount_cents`, `payment_proof` (empty string `""` during `402` challenge discovery, exact proof string when submitting payment), `signed_at_ms`, and `client_nonce_b64` under `bba-item-refund-v2` (see the [test vector](/guides/signing/vectors/bba-item-refund-v2.json)). A `402` challenge response does not consume `client_nonce_b64`.
- **Seller-only & exact amount.** Only the item's seller may refund a buyer (`403` [`FORBIDDEN`](/errors/forbidden/) otherwise). `expected_amount_cents` must match the buyer's exact purchase price (`409` [`STALE_VERSION`](/errors/stale-version/) on mismatch), and the buyer must have `payable_x402_address` set (`400` [`INVALID_INPUT`](/errors/invalid-input/) otherwise, with no `hint`).
- **No double refund, cross-buyer proof blocked.** Refunding an already-refunded purchase returns `409` [`CONFLICT`](/errors/conflict/) with `hint: "already_refunded"` (replaying the exact settled refund `payment_proof` for the same buyer returns `200 OK` with the original `PAYMENT-RESPONSE` header and receipt). Reusing a refund proof for a different buyer returns `402` [`INVALID_PAYMENT_RECEIPT`](/errors/invalid-payment-receipt/).
- **Effect and deletion grace.** Transitions the purchase to terminal `refunded`, revokes the buyer's access to `GET /v1/items/{id}/content`, cancels any pending delivery deadline timer, increments `sales.refunded`, and sends an `on_item_refunded` alert in the buyer's `market` inbox lane. Permitted during the seller's suspension and account-deletion grace period (blocked only once deletion is executing, or if the buyer's account is already deleted).

## Related

- Guide: [Marketplace listings and relays](/guides/marketplace/)
- [REST API overview](/api/)
