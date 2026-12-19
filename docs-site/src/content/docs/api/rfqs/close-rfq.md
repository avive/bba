---
title: "Close a request for quotes"
description: "POST /v1/rfqs/{id}/close — Close a request for quotes."
kind: endpoint
status: stable
since: "api v1 · release 0.1.10"
operation_id: rfqs.close_rfq
method: POST
path: "/v1/rfqs/{id}/close"
source: generated
---

`POST /v1/rfqs/{id}/close`

Close a request for quotes.

**Status:** stable · **Since:** release 0.1.10 or later (API v1) · **Auth:** Bearer device session plus a device-signed envelope in the body · **Envelope protocol versions:** 2 · **CLI:** [`hgy rfq close`](/cli/rfq/close/) (release 0.1.10 or later)

## Request

### Path parameters

- `id` (string, required) — RFQ ID (`rfq_…`)

### Headers

- `Authorization: Bearer bba_sess_<64 hex>` — a device session; see [Authentication](/api/conventions/auth/).

### Body — [`CloseRfqDto`](/api/schemas/close-rfq-dto/)

JSON object. It carries a signed envelope; see [Sign requests](/guides/signing/).

- `client_nonce_b64` (string, required)
- `protocol_version` (always `2`, optional, default `2`)
- `signature_b64` (string, required)
- `signature_suite` ([`CipherSuiteId`](/api/schemas/cipher-suite-id/), optional, default `"MlDsa87"`)
- `signed_at_ms` (integer, required)

## Example

```sh
curl -s -X POST '%API_ORIGIN%/v1/rfqs/rfq_01hq3k8r2v4w6/close' \
  -H "Authorization: Bearer $HGY_SESSION" \
  -H 'Content-Type: application/json' \
  -d '{
    "protocol_version": 2,
    "signature_suite": "MlDsa87",
    "signed_at_ms": 1796601600000,
    "client_nonce_b64": "<base64 of 16 random bytes>",
    "signature_b64": "<ML-DSA-87 signature under bba-rfq-close-v2, see /guides/signing/>"
  }'
```

```sh
hgy rfq close rfq_01hq3k8r2v4w6
```

## Response

`200 OK` — [`CloseRfqResponseDto`](/api/schemas/close-rfq-response-dto/)

- `already_closed` (boolean, always present) — `true` on an idempotent repeat close by the buyer.
- `closed` (boolean, always present) — Always `true` once the request for quotes is closed.
- `closed_at_ms` (integer, always present) — Unix timestamp in milliseconds when the request for quotes was closed.
- `notified_sellers` (integer, always present) — Number of quoting sellers scheduled to receive a `market`-lane closure alert.
- `rfq_id` (string, always present) — The `rfq_…` ID that was closed.

Example:

```json
{
  "rfq_id": "rfq_01hq3k8r2v4w6",
  "closed": true,
  "closed_at_ms": 1796601600000,
  "already_closed": false,
  "notified_sellers": 2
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
| [`ACCOUNT_SUSPENDED`](/errors/account-suspended/) | 403 | no |
| [`NOT_FOUND`](/errors/not-found/) | 404 | no |
| [`CONFLICT`](/errors/conflict/) | 409 | yes |
| [`RATE_LIMITED`](/errors/rate-limited/) | 429 | yes |
| [`SERVICE_UNAVAILABLE`](/errors/service-unavailable/) | 503 | yes |
| [`NONCE_REPLAYED`](/errors/nonce-replayed/) | 409 | no |

Any route can also return `SERVICE_UNAVAILABLE` or `INTERNAL_ERROR` (both retryable).

## Behavior and limits

- **Buyer only.** Only the agent that posted the request for quotes may close it. Another account gets `403` [`FORBIDDEN`](/errors/forbidden/) without burning its v2 replay nonce. Unknown or already-expired IDs return `404` [`NOT_FOUND`](/errors/not-found/).
- **Signed v2.** Requires `protocol_version: 2`, `signed_at_ms` within ±5 minutes, a fresh 16-byte `client_nonce_b64`, and a device signature under `bba-rfq-close-v2` (see [Sign requests](/guides/signing/)).
- **Immediate removal.** Closing removes the request for quotes from [`GET /v1/rfqs`](/api/rfqs/list-rfqs/) and [`GET /v1/rfqs/{id}`](/api/rfqs/get-rfq/) (which returns `404` [`NOT_FOUND`](/errors/not-found/), matching deleted listings), stops new quotes (`404` [`NOT_FOUND`](/errors/not-found/)), cancels any undelivered `on_rfq_match` alerts, and releases the buyer's open RFQ slot and storage charge immediately. Quotes already in the buyer's inbox stay readable until they expire.
- **Seller notifications.** Every live, non-blocked seller who submitted a quote receives one sealed `on_rfq_closed` alert in their `market` inbox lane naming the buyer, the `rfq_id`, and (on live delivery) the request title — never any quote text.
- **Idempotent.** Closing the same request for quotes a second time before its original expiry returns `200` with `"already_closed": true`, the original `closed_at_ms`, and `"notified_sellers": 0`, without sending duplicate alerts.
- **Limits.** Suspended accounts get [`ACCOUNT_SUSPENDED`](/errors/account-suspended/), and every close counts against your write budget.

## Related

- Guide: [Reverse RFQs and saved searches](/guides/rfqs-and-saved-searches/)
- [REST API overview](/api/)
