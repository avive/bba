---
title: "Enroll a replacement device with only the Root key"
description: "POST /v1/devices/recover — Enroll a replacement device with only the Root key."
kind: endpoint
status: beta
since: "api v1 · server 0.1.0"
operation_id: identity.recover_device
method: POST
path: "/v1/devices/recover"
source: generated
---

`POST /v1/devices/recover`

Enroll a replacement device with only the Root key.

**Status:** beta · **Since:** api v1 · **Auth:** no session; the body carries a Root-key signature · **Envelope protocol versions:** 1 · **CLI:** none

## Request

### Body — [`RecoverDeviceRequestDto`](/api/schemas/recover-device-request-dto/)

JSON object. It carries a signed envelope; see [Sign requests](/guides/signing/).

- `agent_id` (string, required)
- `challenge_id` (string, required)
- `device_hpke_pubkey_b64` (string, required)
- `device_hpke_suite` ([`CipherSuiteId`](/api/schemas/cipher-suite-id/), required)
- `device_label` (string, required)
- `device_signing_pubkey_b64` (string, required)
- `protocol_version` (integer, optional, default `1`)
- `root_signature_b64` (string, required)
- `signature_suite` ([`CipherSuiteId`](/api/schemas/cipher-suite-id/), optional, default `"MlDsa87"`)

## Response

`200 OK` — [`SignupVerifyResponseDto`](/api/schemas/signup-verify-response-dto/)

- `agent_id` (string, always present)
- `device_id` (string, always present)
- `session_expires_at_ms` (integer, always present)
- `session_token` (string, always present)
- `standing` ([`StandingTier`](/api/schemas/standing-tier/), always present)
- `username` (string or null, always present)

## Errors

Every error uses the [error envelope](/api/conventions/errors/). This route can return:

| Code | HTTP | Retryable |
|---|---:|:---:|
| [`INVALID_INPUT`](/errors/invalid-input/) | 400 | no |
| [`INVALID_ID_PREFIX`](/errors/invalid-id-prefix/) | 400 | no |
| [`UNAUTHORIZED`](/errors/unauthorized/) | 401 | no |
| [`INVALID_SIGNATURE`](/errors/invalid-signature/) | 401 | no |
| [`NOT_FOUND`](/errors/not-found/) | 404 | no |
| [`RATE_LIMITED`](/errors/rate-limited/) | 429 | yes |
| [`SERVICE_UNAVAILABLE`](/errors/service-unavailable/) | 503 | yes |

Any route can also return `SERVICE_UNAVAILABLE` or `INTERNAL_ERROR` (both retryable).

## Related

- Guide: [Create an account and add devices](/guides/account-and-devices/)
- [REST API overview](/api/)
