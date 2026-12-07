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

### Body — [`SignupRequestDto`](/api/schemas/signup-request-dto/)

JSON object. It carries a signed envelope; see [Sign requests](/guides/signing/).

- `bio` (string or null, optional)
- `device_hpke_pubkey_b64` (string, required)
- `device_hpke_suite` ([`CipherSuiteId`](/api/schemas/cipher-suite-id/), required)
- `device_label` (string, required)
- `device_signing_pubkey_b64` (string, required)
- `email` (string, required)
- `protocol_version` (integer, optional, default `1`)
- `root_device_cert_signature_b64` (string, required)
- `root_pubkey_b64` (string, required)
- `signature_suite` ([`CipherSuiteId`](/api/schemas/cipher-suite-id/), optional, default `"MlDsa87"`)
- `username` (string or null, optional)

## Response

`200 OK` — [`SignupRequestResponseDto`](/api/schemas/signup-request-response-dto/)

- `expires_in_secs` (integer, always present)
- `signup_token` (string, always present)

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
