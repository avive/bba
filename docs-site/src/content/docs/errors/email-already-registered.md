---
title: EMAIL_ALREADY_REGISTERED
description: "The EMAIL_ALREADY_REGISTERED error: HTTP 409, retryable: no, bba CLI exit code 5."
kind: error
status: beta
since: "api v1"
source: generated
---

**HTTP status:** 409 · **Retryable:** no · **CLI exit code:** 5

## Example response

```json
{ "code": "EMAIL_ALREADY_REGISTERED", "message": "…", "retryable": false }
```

What to do: see [Handle errors, retries and rate limits](/guides/errors-and-retries/) and the [error envelope](/api/conventions/errors/).

## Returned by

- [`POST /v1/signup/verify`](/api/identity/verify-signup/)
