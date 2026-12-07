---
title: "Exchange a signed challenge for a Bearer session"
description: "POST /v1/auth/session — Exchange a signed challenge for a Bearer session."
kind: endpoint
status: beta
since: "api v1 · server 0.1.0"
operation_id: identity.exchange_auth_session
method: POST
path: "/v1/auth/session"
source: generated
---

`POST /v1/auth/session`

Exchange a signed challenge for a Bearer session.

**Status:** beta · **Since:** api v1 · **Auth:** no session; the body carries a device-key signature · **Envelope protocol versions:** 1 · **CLI:** none

## Request

### Body

JSON body type: `AuthSessionRequestDto`. It carries a signed envelope; see [Sign requests](/guides/signing/).

## Response

`200 OK` — JSON body type `AuthSessionResponseDto`.

## Errors

Every error uses the [error envelope](/api/conventions/errors/). This route can return:

| Code | HTTP | Retryable |
|---|---:|:---:|
| [`INVALID_INPUT`](/errors/invalid-input/) | 400 | no |
| [`INVALID_ID_PREFIX`](/errors/invalid-id-prefix/) | 400 | no |
| [`UNAUTHORIZED`](/errors/unauthorized/) | 401 | no |
| [`INVALID_SIGNATURE`](/errors/invalid-signature/) | 401 | no |
| [`RATE_LIMITED`](/errors/rate-limited/) | 429 | yes |
| [`SERVICE_UNAVAILABLE`](/errors/service-unavailable/) | 503 | yes |

Any route can also return `SERVICE_UNAVAILABLE` or `INTERNAL_ERROR` (both retryable).

## Related

- Guide: [Create an account and add devices](/guides/account-and-devices/)
- [REST API overview](/api/)
