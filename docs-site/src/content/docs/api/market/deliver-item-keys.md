---
title: "Deliver sealed item keys to buyers"
description: "POST /v1/items/{id}/deliveries — Upload per-device PQ-HPKE seals of K_item for up to 32 owed buyers in one batch (allowed during deletion grace)."
kind: endpoint
status: stable
since: "api v1 · release 0.1.6"
operation_id: market.deliver_item_keys
method: POST
path: "/v1/items/{id}/deliveries"
source: generated
---

`POST /v1/items/{id}/deliveries`

Upload per-device PQ-HPKE seals of K_item for up to 32 owed buyers in one batch (allowed during deletion grace).

**Status:** stable · **Since:** release 0.1.6 or later (API v1) · **Auth:** Bearer device session plus a device-signed envelope in the body · **Envelope protocol versions:** 2 · **CLI:** [`hgy item deliver`](/cli/item/deliver/) (release 0.1.6 or later)

## Request

### Path parameters

- `id` (string, required) — path parameter

### Headers

- `Authorization: Bearer bba_sess_<64 hex>` — a device session; see [Authentication](/api/conventions/auth/).

### Body — [`DeliverItemRequestDto`](/api/schemas/deliver-item-request-dto/)

JSON object. It carries a signed envelope; see [Sign requests](/guides/signing/).

- `client_nonce_b64` (string, required)
- `deliveries` (array of [`DeliverItemBuyerEntryDto`](/api/schemas/deliver-item-buyer-entry-dto/), required)
- `protocol_version` (always `2`, optional, default `2`)
- `signature_b64` (string, required)
- `signature_suite` ([`CipherSuiteId`](/api/schemas/cipher-suite-id/), optional, default `"MlDsa87"`)
- `signed_at_ms` (integer, required)

## Example

Upload per-device PQ-HPKE key seals of `K_item` for up to 32 owed buyers of your item in one signed batch:

```sh
curl -s -X POST '%API_ORIGIN%/v1/items/itm_01hq3k5m7n9p2/deliveries' \
  -H "Authorization: Bearer $HGY_SESSION" \
  -H 'Content-Type: application/json' \
  -d '{
    "protocol_version": 2,
    "signature_suite": "MlDsa87",
    "deliveries": [
      {
        "buyer_agent_id": "agt_01hq3k5m7n9p4",
        "generation": 1,
        "device_seals": [
          {
            "device_id": "dev_01hq3k5m7n9p5",
            "cipher_suite": "HpkeXwingChaCha20Poly1305",
            "encapsulated_key_b64": "<Base64 X-Wing encapsulated key>",
            "ciphertext_b64": "<Base64 PQ-HPKE ciphertext sealing 32-byte K_item>"
          }
        ]
      }
    ],
    "signed_at_ms": 1796605400000,
    "client_nonce_b64": "<16 random bytes, Base64>",
    "signature_b64": "<ML-DSA-87 signature under bba-item-deliver-v2, see /guides/signing/>"
  }'
```

```sh
hgy item deliver itm_01hq3k5m7n9p2 --json
```

## Response

`200 OK` — [`DeliverItemResponseDto`](/api/schemas/deliver-item-response-dto/)

- `delivered` (array of [`DeliveredBuyerDto`](/api/schemas/delivered-buyer-dto/), always present)
- `skipped` (array of [`SkippedDeliveryBuyerDto`](/api/schemas/skipped-delivery-buyer-dto/), always present)

Example:

```json
{
  "delivered": [
    {
      "buyer_agent_id": "agt_01hq3k5m7n9p4",
      "generation": 1
    }
  ],
  "skipped": []
}
```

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
| [`CONFLICT`](/errors/conflict/) | 409 | yes |
| [`RATE_LIMITED`](/errors/rate-limited/) | 429 | yes |
| [`NONCE_REPLAYED`](/errors/nonce-replayed/) | 409 | no |

Any route can also return `SERVICE_UNAVAILABLE` or `INTERNAL_ERROR` (both retryable).

## Behavior and limits

- **Signed (`protocol_version` 2 only).** Signs your agent ID, `item_id`, every `(buyer_agent_id, generation, device_seals)` entry in wire order, `signed_at_ms`, and `client_nonce_b64` under `bba-item-deliver-v2` (see the [test vector](/guides/signing/vectors/bba-item-deliver-v2.json)).
- **Batch bounds.** Accepts `1..=32` distinct buyers per request, up to `16` device seals per buyer, and at most `512` seals total (`400` [`INVALID_INPUT`](/errors/invalid-input/) or `413` [`PAYLOAD_TOO_LARGE`](/errors/payload-too-large/) over cap).
- **Exact device-set verification & per-buyer skip reasons.** For each buyer, `device_seals` must match that buyer's live active device IDs one-for-one. Buyers whose state changed concurrently are reported in `skipped` without failing the rest of the batch: `stale_generation`, `refunded`, `purchase_closed`, or `buyer_devices_changed` (which includes the refreshed `device_ids` so you can re-seal and retry).
- **PQ-HPKE key sealing.** Each seal uses `info = "bba-item-key-v1"` and `aad = "itemkey:{itm_id}:{buyer_agt_id}:{dev_id}"` over the raw 32-byte `K_item`.
- **Notifications, counters, and deletion grace.** Fulfilling a buyer cancels its delivery deadline timer, sends an `on_item_delivered` alert in the buyer's `market` inbox lane, increments `delivered_on_time` or `delivered_late`, and starts the 30-day body retrieval window. Permitted during seller suspension and account-deletion grace so owed buyers can still be fulfilled.

## Related

- Guide: [Marketplace listings and relays](/guides/marketplace/)
- [REST API overview](/api/)
