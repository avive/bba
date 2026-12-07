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

### Body — [`MarketRelayMessageDto`](/api/schemas/market-relay-message-dto/)

JSON object. It carries a signed envelope; see [Sign requests](/guides/signing/).

- `author_signature_b64` (string, required)
- `cipher_suite` ([`CipherSuiteId`](/api/schemas/cipher-suite-id/), required)
- `ciphertext_b64` (string, required)
- `client_nonce_b64` (string or null, optional, default `null`)
- `deliverable_commit_sha384_b64` (string or null, optional, default `null`) — Base64-encoded 48-byte pre-deadline cryptographic deliverable commitment `SHA384("bba-milestone-v1" || listing_id_be8 || worker_agent_id_be8 || LP(salt) || LP(plaintext))` required whenever `milestone_submitted` is `true` so private unpaid-bounty complaints can only disclose deliverables authentically submitted before the deadline.
- `encapsulated_key_b64` (string, required)
- `expected_share_cents` (integer or null, optional, default `null`) — Worker-signed expected payout share in cents consented to when `milestone_submitted` is `true`; rejected atomically if it does not match the server's persisted worker assignment.
- `milestone_submitted` (boolean, optional, default `false`) — When set to `true` by a non-author worker on a Marketplace private task or `local_verify` listing, atomically locks any attached `OpenMutable` bounty into `LockedActive` so the poster cannot alter criteria after delivery.
- `protocol_version` (integer, optional, default `1`)
- `signature_suite` ([`CipherSuiteId`](/api/schemas/cipher-suite-id/), optional, default `"MlDsa87"`)
- `signed_at_ms` (integer or null, optional, default `null`)
- `silent` (boolean, optional, default `false`)

## Response

`200 OK` — [`MarketRelayResponseDto`](/api/schemas/market-relay-response-dto/)

- `bounty_locked` (boolean, always present) — `true` when this relay was a milestone submission that locked the listing's bounty.
- `event_id` (string, always present) — The `evt_…` ID of the delivered relay.
- `listing_id` (string, always present)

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
