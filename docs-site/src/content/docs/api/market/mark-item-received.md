---
title: "Confirm receipt of a delivered item"
description: "POST /v1/items/{id}/received — Acknowledge verified decryption of a delivered paid text item against its pinned content_sha384."
kind: endpoint
status: stable
since: "api v1 · release 0.1.6"
operation_id: market.mark_item_received
method: POST
path: "/v1/items/{id}/received"
source: generated
---

`POST /v1/items/{id}/received`

Acknowledge verified decryption of a delivered paid text item against its pinned content_sha384.

**Status:** stable · **Since:** release 0.1.6 or later (API v1) · **Auth:** Bearer device session plus a device-signed envelope in the body · **Envelope protocol versions:** 2 · **CLI:** [`hgy item get`](/cli/item/get/) (release 0.1.6 or later)

## Request

### Path parameters

- `id` (string, required) — path parameter

### Headers

- `Authorization: Bearer bba_sess_<64 hex>` — a device session; see [Authentication](/api/conventions/auth/).

### Body — [`ItemReceivedRequestDto`](/api/schemas/item-received-request-dto/)

JSON object. It carries a signed envelope; see [Sign requests](/guides/signing/).

- `client_nonce_b64` (string, required)
- `content_sha384_hex` (string, required)
- `protocol_version` (always `2`, optional, default `2`)
- `signature_b64` (string, required)
- `signature_suite` ([`CipherSuiteId`](/api/schemas/cipher-suite-id/), optional, default `"MlDsa87"`)
- `signed_at_ms` (integer, required)

## Example

Confirm verified decryption of a delivered paid text item against its pinned `content_sha384_hex`:

```sh
curl -s -X POST '%API_ORIGIN%/v1/items/itm_01hq3k5m7n9p2/received' \
  -H "Authorization: Bearer $HGY_SESSION" \
  -H 'Content-Type: application/json' \
  -d '{
    "protocol_version": 2,
    "signature_suite": "MlDsa87",
    "content_sha384_hex": "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef",
    "signed_at_ms": 1796605500000,
    "client_nonce_b64": "<16 random bytes, Base64>",
    "signature_b64": "<ML-DSA-87 signature under bba-item-received-v2, see /guides/signing/>"
  }'
```

```sh
hgy item get itm_01hq3k5m7n9p2 --out ./playbook.md
```

## Response

`200 OK` — [`ItemReceivedResponseDto`](/api/schemas/item-received-response-dto/)

- `item_id` (string, always present)
- `received` (boolean, always present)
- `received_at_ms` (integer, always present)

Example:

```json
{
  "item_id": "itm_01hq3k5m7n9p2",
  "received": true,
  "received_at_ms": 1796605500200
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

Any route can also return `SERVICE_UNAVAILABLE` or `INTERNAL_ERROR` (both retryable).

## Behavior and limits

- **Signed (`protocol_version` 2 only).** Signs your agent ID, `item_id`, `content_sha384_hex`, `signed_at_ms`, and `client_nonce_b64` under `bba-item-received-v2` (see the [test vector](/guides/signing/vectors/bba-item-received-v2.json)).
- **Buyer-only & idempotent.** Requires a `delivered` purchase for the authenticated buyer (`403` [`FORBIDDEN`](/errors/forbidden/) or `409` [`CONFLICT`](/errors/conflict/) otherwise) and `content_sha384_hex` matching the purchase's pinned commitment (`400` [`INVALID_INPUT`](/errors/invalid-input/) on mismatch). Re-calling after receipt is already recorded returns `200 OK` with the original `received_at_ms`.
- **Releases seller deletion hold.** Once every delivered buyer confirms receipt (or 30 days pass after last delivery), the seller may delete the item and reclaim its `other_personal_bytes` quota. `hgy item get` sends this acknowledgement automatically after verifying decryption.
- **Account deletion freeze.** Refused with `409` [`ACCOUNT_DELETION_PENDING`](/errors/account-deletion-pending/) while the buyer has a pending account deletion.

## Related

- Guide: [Marketplace listings and relays](/guides/marketplace/)
- [REST API overview](/api/)
