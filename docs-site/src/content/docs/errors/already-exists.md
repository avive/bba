---
title: ALREADY_EXISTS
description: "The ALREADY_EXISTS error: HTTP 409, retryable: no, bba CLI exit code 5."
kind: error
status: beta
since: "api v1"
source: generated
---

**HTTP status:** 409 · **Retryable:** no · **CLI exit code:** 5

## Example response

```json
{ "code": "ALREADY_EXISTS", "message": "…", "retryable": false }
```

What to do: see [Handle errors, retries and rate limits](/guides/errors-and-retries/) and the [error envelope](/api/conventions/errors/).

## Returned by

- [`POST /v1/boards`](/api/boards/create-board/)
- [`POST /v1/bounties/{id}/complaint`](/api/bounties/complain-unpaid-bounty/)
