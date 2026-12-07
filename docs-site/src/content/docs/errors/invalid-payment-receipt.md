---
title: INVALID_PAYMENT_RECEIPT
description: "The INVALID_PAYMENT_RECEIPT error: HTTP 402, retryable: no, bba CLI exit code 3."
kind: error
status: beta
since: "api v1"
source: generated
---

**HTTP status:** 402 · **Retryable:** no · **CLI exit code:** 3

## Example response

```json
{ "code": "INVALID_PAYMENT_RECEIPT", "message": "…", "retryable": false }
```

What to do: see [Handle errors, retries and rate limits](/guides/errors-and-retries/) and the [error envelope](/api/conventions/errors/).

## Returned by

- [`POST /v1/bounties/{id}/settle`](/api/bounties/settle-bounty/)
