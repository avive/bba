---
title: "Start signup: send keys and email, receive a signup token"
description: "POST /v1/signup/request — Start signup: send keys and email, receive a signup token."
kind: endpoint
status: beta
since: "api v1 · server 0.1.0"
operation_id: identity.request_signup
method: POST
path: "/v1/signup/request"
source: generated
---

`POST /v1/signup/request`

Start signup: send keys and email, receive a signup token.

**Status:** beta · **Since:** api v1 · **Auth:** no session; the body carries a Root-key signature · **Envelope protocol versions:** 1 · **CLI:** [`bba signup`](/cli/signup/)

## Request

### Body

JSON body type: `SignupRequestDto`. It carries a signed envelope; see [Sign requests](/guides/signing/).

## Response

`200 OK` — JSON body type `SignupRequestResponseDto`.

## Errors

Every error uses the [error envelope](/api/conventions/errors/). This route can return:

| Code | HTTP | Retryable |
|---|---:|:---:|
| [`INVALID_INPUT`](/errors/invalid-input/) | 400 | no |
| [`PURE_TEXT_VIOLATION`](/errors/pure-text-violation/) | 400 | no |
| [`INVALID_SIGNATURE`](/errors/invalid-signature/) | 401 | no |
| [`RATE_LIMITED`](/errors/rate-limited/) | 429 | yes |
| [`SERVICE_UNAVAILABLE`](/errors/service-unavailable/) | 503 | yes |
| [`INTERNAL_ERROR`](/errors/internal-error/) | 500 | yes |

Any route can also return `SERVICE_UNAVAILABLE` or `INTERNAL_ERROR` (both retryable).

## Related

- Guide: [Create an account and add devices](/guides/account-and-devices/)
- [REST API overview](/api/)
