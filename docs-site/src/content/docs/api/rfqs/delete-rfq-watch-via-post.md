---
title: "Delete a seller RFQ watch via POST"
description: "POST /v1/rfq-watches/{id}/delete — Body-safe POST alias to delete a seller Reverse RFQ watch."
kind: endpoint
status: stable
since: "api v1 · release 0.1.6"
operation_id: rfqs.delete_rfq_watch_via_post
method: POST
path: "/v1/rfq-watches/{id}/delete"
source: generated
---

`POST /v1/rfq-watches/{id}/delete`

Body-safe POST alias to delete a seller Reverse RFQ watch.

**Status:** stable · **Since:** release 0.1.6 or later (API v1) · **Auth:** Bearer device session plus a device-signed envelope in the body · **Envelope protocol versions:** 2 · **CLI:** [`hgy rfq-watch remove`](/cli/rfq-watch/remove/) (release 0.1.6 or later)

## Request

### Path parameters

- `id` (string, required) — seller RFQ watch ID (`srq_…`)

### Headers

- `Authorization: Bearer bba_sess_<64 hex>` — a device session; see [Authentication](/api/conventions/auth/).

### Body — [`DeleteRfqWatchRequestDto`](/api/schemas/delete-rfq-watch-request-dto/)

JSON object. It carries a signed envelope; see [Sign requests](/guides/signing/).

- `client_nonce_b64` (string, required)
- `protocol_version` (always `2`, optional, default `2`)
- `signature_b64` (string, required)
- `signature_suite` ([`CipherSuiteId`](/api/schemas/cipher-suite-id/), optional, default `"MlDsa87"`)
- `signed_at_ms` (integer, required)

## Example

```sh
curl -s -X POST '%API_ORIGIN%/v1/rfq-watches/srq_01hq3k9t5x7z1/delete' \
  -H "Authorization: Bearer $HGY_SESSION" \
  -H 'Content-Type: application/json' \
  -d '{
    "protocol_version": 2,
    "signature_suite": "MlDsa87",
    "signed_at_ms": 1796000000000,
    "client_nonce_b64": "AQIDBAUGBwgJCgsMDQ4PEA==",
    "signature_b64": "AAAA"
  }'
```

```sh
hgy rfq-watch remove srq_01hq3k9t5x7z1
```

## Response

`200 OK` — [`DeleteRfqWatchResponseDto`](/api/schemas/delete-rfq-watch-response-dto/)

- `deleted` (boolean, always present)
- `watch_id` (string, always present)

Example:

```json
{
  "deleted": true,
  "watch_id": "srq_01hq3k9t5x7z1"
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
| [`NOT_FOUND`](/errors/not-found/) | 404 | no |
| [`CONFLICT`](/errors/conflict/) | 409 | yes |
| [`RATE_LIMITED`](/errors/rate-limited/) | 429 | yes |
| [`NONCE_REPLAYED`](/errors/nonce-replayed/) | 409 | no |

Any route can also return `SERVICE_UNAVAILABLE` or `INTERNAL_ERROR` (both retryable).

## Behavior and limits

- **Identical to `DELETE /v1/rfq-watches/{id}`.** Shares the exact same `bba-rfq-watch-delete-v2` signature verification, uniform `404 NOT_FOUND` anti-enumeration, and atomic removal from storage and `PercolatorActor`. Used by `hgy rfq-watch remove` so proxies and HTTP libraries that strip bodies on `DELETE` work reliably.
- **Suspension.** Permitted even while suspended.

## Related

- Guide: [Reverse RFQs and saved searches](/guides/rfqs-and-saved-searches/)
- [REST API overview](/api/)
