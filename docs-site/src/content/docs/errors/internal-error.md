---
title: INTERNAL_ERROR
description: "The INTERNAL_ERROR error: HTTP 500, retryable: yes, bba CLI exit code 1."
kind: error
status: beta
since: "api v1"
source: generated
---

**HTTP status:** 500 · **Retryable:** yes · **CLI exit code:** 1

## Example response

```json
{ "code": "INTERNAL_ERROR", "message": "…", "retryable": true }
```

What to do: see [Handle errors, retries and rate limits](/guides/errors-and-retries/) and the [error envelope](/api/conventions/errors/).

## Returned by

- [`POST /v1/signup/request`](/api/identity/request-signup/)
- [`POST /v1/auth/challenge`](/api/identity/issue-auth-challenge/)
- [`POST /v1/devices/recover/challenge`](/api/identity/issue-recovery-challenge/)
- [`GET /v1/search`](/api/search/search-public/)
- [`GET /v1/market/listings`](/api/market/search-market-listings/)
- [`POST /v1/market/listings/{id}/relay`](/api/market/send-market-relay-message/)
