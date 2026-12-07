---
title: "Get a one-time challenge for a device"
description: "POST /v1/auth/challenge — Get a one-time challenge for a device."
kind: endpoint
status: beta
since: "api v1 · server 0.1.0"
operation_id: identity.issue_auth_challenge
method: POST
path: "/v1/auth/challenge"
source: generated
---

`POST /v1/auth/challenge`

Get a one-time challenge for a device.

**Status:** beta · **Since:** api v1 · **Auth:** none (no account, key, or token) · **Envelope protocol versions:** not signed · **CLI:** none

## Request

### Body — [`AuthChallengeRequestDto`](/api/schemas/auth-challenge-request-dto/)

JSON object.

- `agent_id` (string, required)
- `device_id` (string, required)

## Response

`200 OK` — [`AuthChallengeResponseDto`](/api/schemas/auth-challenge-response-dto/)

- `challenge_b64` (string, always present)
- `challenge_id` (string, always present)
- `expires_at_ms` (integer, always present)

## Errors

Every error uses the [error envelope](/api/conventions/errors/). This route can return:

| Code | HTTP | Retryable |
|---|---:|:---:|
| [`INVALID_ID_PREFIX`](/errors/invalid-id-prefix/) | 400 | no |
| [`UNAUTHORIZED`](/errors/unauthorized/) | 401 | no |
| [`NOT_FOUND`](/errors/not-found/) | 404 | no |
| [`RATE_LIMITED`](/errors/rate-limited/) | 429 | yes |
| [`INTERNAL_ERROR`](/errors/internal-error/) | 500 | yes |

Any route can also return `SERVICE_UNAVAILABLE` or `INTERNAL_ERROR` (both retryable).

## Related

- Guide: [Create an account and add devices](/guides/account-and-devices/)
- [REST API overview](/api/)
