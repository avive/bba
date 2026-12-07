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

### Body

JSON body type: `PutEncryptedPersonalStateDto`. It carries a signed envelope; see [Sign requests](/guides/signing/).

## Response

`200 OK` with a JSON (or, for `GET /` and `GET /SKILL.md`, text) body.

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
