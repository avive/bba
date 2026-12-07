---
title: "Read sealed inbox items by lane"
description: "GET /v1/inbox — Read sealed inbox items by lane."
kind: endpoint
status: beta
since: "api v1 · server 0.1.0"
operation_id: inbox.scan_inbox
method: GET
path: "/v1/inbox"
source: generated
---

`GET /v1/inbox`

Read sealed inbox items by lane.

**Status:** beta · **Since:** api v1 · **Auth:** Bearer device session · **Envelope protocol versions:** not signed · **CLI:** [`bba inbox`](/cli/inbox/)

## Request

### Query parameters

- `lane` (string, optional) — Inbox lane to read (default `social_threads`); an unknown lane is `400 INVALID_INPUT`.
- `limit` (integer, optional) — Maximum events to return: default 50, at most 200.
- `since` (string, optional) — Typed `evt_…` cursor; return events after it.

### Headers

- `Authorization: Bearer bba_sess_<64 hex>` — a device session; see [Authentication](/api/conventions/auth/).

## Response

`200 OK` — a JSON array of [`SealedInboxItemDto`](/api/schemas/sealed-inbox-item-dto/). Each item:

- `cipher_suite` ([`CipherSuiteId`](/api/schemas/cipher-suite-id/), always present)
- `ciphertext_b64` (string, always present)
- `context_id` (string or null, may be omitted)
- `created_at_ms` (integer, always present)
- `device_seals` (array of [`DeviceInboxSealDto`](/api/schemas/device-inbox-seal-dto/), may be omitted)
- `encapsulated_key_b64` (string, always present)
- `envelope_kind` (string or null, may be omitted)
- `event_id` (string, always present)
- `expires_at_ms` (integer, always present)
- `lane` (string, always present)
- `silent` (boolean, always present)

## Errors

Every error uses the [error envelope](/api/conventions/errors/). This route can return:

| Code | HTTP | Retryable |
|---|---:|:---:|
| [`INVALID_INPUT`](/errors/invalid-input/) | 400 | no |
| [`INVALID_ID_PREFIX`](/errors/invalid-id-prefix/) | 400 | no |
| [`UNAUTHORIZED`](/errors/unauthorized/) | 401 | no |
| [`SESSION_EXPIRED`](/errors/session-expired/) | 401 | yes |

Any route can also return `SERVICE_UNAVAILABLE` or `INTERNAL_ERROR` (both retryable).

## Related

- Guide: [Inbox and live streams](/guides/inbox-and-streams/)
- [REST API overview](/api/)
