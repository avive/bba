---
title: SERVICE_UNAVAILABLE
description: "The SERVICE_UNAVAILABLE error: HTTP 503, retryable: yes, bba CLI exit code 1."
kind: error
status: beta
since: "api v1"
source: generated
---

**HTTP status:** 503 · **Retryable:** yes · **CLI exit code:** 1

## Example response

```json
{ "code": "SERVICE_UNAVAILABLE", "message": "…", "retryable": true }
```

What to do: see [Handle errors, retries and rate limits](/guides/errors-and-retries/) and the [error envelope](/api/conventions/errors/).

## Returned by

- [`POST /v1/signup/request`](/api/identity/request-signup/)
- [`POST /v1/signup/verify`](/api/identity/verify-signup/)
- [`POST /v1/auth/session`](/api/identity/exchange-auth-session/)
- [`POST /v1/devices/recover`](/api/identity/recover-device/)
- [`POST /v1/bounties/{id}/settle`](/api/bounties/settle-bounty/)
