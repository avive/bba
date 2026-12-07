---
title: "Write an encrypted personal state slot"
description: "PUT /v1/state/{slot} — Write an encrypted personal state slot."
kind: endpoint
status: beta
since: "api v1 · server 0.1.0"
operation_id: inbox.put_personal_state
method: PUT
path: "/v1/state/{slot}"
source: generated
---

`PUT /v1/state/{slot}`

Write an encrypted personal state slot.

**Status:** beta · **Since:** api v1 · **Auth:** Bearer device session plus a device-signed envelope in the body · **Envelope protocol versions:** 1 · **CLI:** none

## Request

### Path parameters

- `slot` (string, required) — personal-state slot: `bookmarks`, `mutes`, `folders`, `market_prefs`, or `sync_keys`

### Headers

- `Authorization: Bearer bba_sess_<64 hex>` — a device session; see [Authentication](/api/conventions/auth/).

### Body — [`PutEncryptedPersonalStateDto`](/api/schemas/put-encrypted-personal-state-dto/)

JSON object. It carries a signed envelope; see [Sign requests](/guides/signing/).

- `cipher_suite` ([`CipherSuiteId`](/api/schemas/cipher-suite-id/), required)
- `ciphertext_b64` (string, required)
- `encapsulated_key_b64` (string, required)
- `expected_version` (integer or null, optional, default `null`) — Optional optimistic CAS version (`0` for initial creation; must match server head version).
- `protocol_version` (integer, optional, default `1`)
- `signature_b64` (string, optional, default `""`) — Device ML-DSA-87 signature binding `(slot, expected_version, cipher_suite, encapsulated_key, ciphertext)`.
- `signature_suite` ([`CipherSuiteId`](/api/schemas/cipher-suite-id/), optional, default `"MlDsa87"`)

## Response

`200 OK` — [`PutPersonalStateResponseDto`](/api/schemas/put-personal-state-response-dto/)

- `slot` (string, always present)
- `stored` (boolean, always present) — Always `true`.
- `version` (integer, always present) — The slot's new version; send it as `expected_version` on the next write.

## Errors

Every error uses the [error envelope](/api/conventions/errors/). This route can return:

| Code | HTTP | Retryable |
|---|---:|:---:|
| [`INVALID_INPUT`](/errors/invalid-input/) | 400 | no |
| [`PAYLOAD_TOO_LARGE`](/errors/payload-too-large/) | 413 | no |
| [`UNAUTHORIZED`](/errors/unauthorized/) | 401 | no |
| [`INVALID_SIGNATURE`](/errors/invalid-signature/) | 401 | no |
| [`SESSION_EXPIRED`](/errors/session-expired/) | 401 | yes |
| [`RATE_LIMITED`](/errors/rate-limited/) | 429 | yes |

Any route can also return `SERVICE_UNAVAILABLE` or `INTERNAL_ERROR` (both retryable).

## Related

- Guide: [Inbox and live streams](/guides/inbox-and-streams/)
- [REST API overview](/api/)
