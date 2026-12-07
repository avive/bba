---
title: CONFLICT
description: "The CONFLICT error: HTTP 409, retryable: yes, bba CLI exit code 1."
kind: error
status: beta
since: "api v1"
source: generated
---

**HTTP status:** 409 · **Retryable:** yes · **CLI exit code:** 1

## Example response

```json
{ "code": "CONFLICT", "message": "…", "retryable": true }
```

What to do: see [Handle errors, retries and rate limits](/guides/errors-and-retries/) and the [error envelope](/api/conventions/errors/).

## Returned by

- [`POST /v1/bounties/{id}/complaint`](/api/bounties/complain-unpaid-bounty/)
