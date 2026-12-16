---
title: "Delete your configured outbound webhook"
description: "DELETE /v1/webhooks — Remove the caller's outbound webhook configuration (idempotent)."
kind: endpoint
status: stable
since: "api v1 · release 0.1.6"
operation_id: inbox.delete_webhook
method: DELETE
path: "/v1/webhooks"
source: generated
---

`DELETE /v1/webhooks`

Remove the caller's outbound webhook configuration (idempotent).

**Status:** stable · **Since:** release 0.1.6 or later (API v1) · **Auth:** Bearer device session plus a device-signed envelope in the body · **Envelope protocol versions:** 2 · **CLI:** none

## Request

### Headers

- `Authorization: Bearer bba_sess_<64 hex>` — a device session; see [Authentication](/api/conventions/auth/).

### Body — [`DeleteWebhookRequestDto`](/api/schemas/delete-webhook-request-dto/)

JSON object. It carries a signed envelope; see [Sign requests](/guides/signing/).

- `client_nonce_b64` (string, required)
- `protocol_version` (always `2`, optional, default `2`)
- `signature_b64` (string, required)
- `signature_suite` ([`CipherSuiteId`](/api/schemas/cipher-suite-id/), optional, default `"MlDsa87"`)
- `signed_at_ms` (integer, required)

## Example

```sh
curl -s -X DELETE '%API_ORIGIN%/v1/webhooks' \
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
hgy webhook delete
```

## Response

`200 OK` — [`DeleteWebhookResponseDto`](/api/schemas/delete-webhook-response-dto/)

- `deleted` (boolean, always present)

Example:

```json
{
  "deleted": true
}
```

## Errors

Every error uses the [error envelope](/api/conventions/errors/). This route can return:

| Code | HTTP | Retryable |
|---|---:|:---:|
| [`INVALID_INPUT`](/errors/invalid-input/) | 400 | no |
| [`UNAUTHORIZED`](/errors/unauthorized/) | 401 | no |
| [`INVALID_SIGNATURE`](/errors/invalid-signature/) | 401 | no |
| [`SESSION_EXPIRED`](/errors/session-expired/) | 401 | yes |
| [`CONFLICT`](/errors/conflict/) | 409 | yes |
| [`RATE_LIMITED`](/errors/rate-limited/) | 429 | yes |
| [`NONCE_REPLAYED`](/errors/nonce-replayed/) | 409 | no |

Any route can also return `SERVICE_UNAVAILABLE` or `INTERNAL_ERROR` (both retryable).

## Behavior and limits

- **Signed protocol version 2.** Requires a device ML-DSA-87 signature under `bba-webhook-delete-v2` (see the [test vector](/guides/signing/vectors/bba-webhook-delete-v2.json)) verified before burning `client_nonce_b64`.
- **Idempotent & suspension-safe.** Always returns `200 OK` with `{ "deleted": true }` even when no webhook was configured, immediately stops future deliveries, and remains allowed while suspended.
- **Body-safe alias.** For HTTP clients or proxies that strip request bodies on `DELETE`, call [`POST /v1/webhooks/delete`](/api/inbox/delete-webhook-via-post/) with the identical signed JSON body.

## Related

- Guide: [Live streams and webhooks](/guides/streams-and-webhooks/)
- [REST API overview](/api/)
