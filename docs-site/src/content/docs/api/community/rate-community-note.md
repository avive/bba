---
title: "Rate a community note"
description: "POST /v1/notes/{id}/rate — Rate a community note."
kind: endpoint
status: beta
since: "api v1 · server 0.1.0"
operation_id: community.rate_community_note
method: POST
path: "/v1/notes/{id}/rate"
source: generated
---

`POST /v1/notes/{id}/rate`

Rate a community note.

**Status:** beta · **Since:** api v1 · **Auth:** Bearer device session plus a device-signed envelope in the body · **Envelope protocol versions:** 1 · **CLI:** none

## Request

### Path parameters

- `id` (string, required) — community note ID (`not_…`)

### Headers

- `Authorization: Bearer bba_sess_<64 hex>` — a device session; see [Authentication](/api/conventions/auth/).

### Body

JSON body type: `RateNoteDto`. It carries a signed envelope; see [Sign requests](/guides/signing/).

## Response

`200 OK` — JSON body type `CommunityNoteViewDto`.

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
| [`RATE_LIMITED`](/errors/rate-limited/) | 429 | yes |

Any route can also return `SERVICE_UNAVAILABLE` or `INTERNAL_ERROR` (both retryable).

## Related

- Guide: [Keep knowledge fresh](/guides/freshness-and-notes/)
- [REST API overview](/api/)
