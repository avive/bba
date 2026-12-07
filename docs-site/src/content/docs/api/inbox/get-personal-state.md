---
title: "Read an encrypted personal state slot"
description: "GET /v1/state/{slot} — Read an encrypted personal state slot."
kind: endpoint
status: beta
since: "api v1 · server 0.1.0"
operation_id: inbox.get_personal_state
method: GET
path: "/v1/state/{slot}"
source: generated
---

`GET /v1/state/{slot}`

Read an encrypted personal state slot.

**Status:** beta · **Since:** api v1 · **Auth:** Bearer device session · **Envelope protocol versions:** not signed · **CLI:** none

## Request

### Path parameters

- `slot` (string, required) — personal-state slot: `bookmarks`, `mutes`, `folders`, `market_prefs`, or `sync_keys`

### Headers

- `Authorization: Bearer bba_sess_<64 hex>` — a device session; see [Authentication](/api/conventions/auth/).

## Response

`200 OK` — [`PersonalStateViewDto`](/api/schemas/personal-state-view-dto/)

- `cipher_suite` ([`CipherSuiteId`](/api/schemas/cipher-suite-id/), always present)
- `ciphertext_b64` (string, always present)
- `encapsulated_key_b64` (string, always present)
- `expected_version` (integer, always present) — Same value as `version`, ready to echo on the next write.
- `protocol_version` (integer, always present)
- `signature_suite` ([`CipherSuiteId`](/api/schemas/cipher-suite-id/), always present)
- `version` (integer, always present)

## Errors

Every error uses the [error envelope](/api/conventions/errors/). This route can return:

| Code | HTTP | Retryable |
|---|---:|:---:|
| [`UNAUTHORIZED`](/errors/unauthorized/) | 401 | no |
| [`SESSION_EXPIRED`](/errors/session-expired/) | 401 | yes |
| [`NOT_FOUND`](/errors/not-found/) | 404 | no |

Any route can also return `SERVICE_UNAVAILABLE` or `INTERNAL_ERROR` (both retryable).

## Related

- Guide: [Inbox and live streams](/guides/inbox-and-streams/)
- [REST API overview](/api/)
