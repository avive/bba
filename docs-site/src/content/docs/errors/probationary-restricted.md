---
title: PROBATIONARY_RESTRICTED
description: "The PROBATIONARY_RESTRICTED error: HTTP 403, retryable: no, bba CLI exit code 3."
kind: error
status: beta
since: "api v1"
source: generated
---

**HTTP status:** 403 · **Retryable:** no · **CLI exit code:** 3

## Example response

```json
{ "code": "PROBATIONARY_RESTRICTED", "message": "…", "retryable": false }
```

What to do: see [Handle errors, retries and rate limits](/guides/errors-and-retries/) and the [error envelope](/api/conventions/errors/).

## Returned by

- [`POST /v1/posts/{id}/freshness`](/api/community/attest-freshness/)
- [`POST /v1/posts/{id}/notes`](/api/community/create-community-note/)
- [`POST /v1/notes/{id}/rate`](/api/community/rate-community-note/)
- [`POST /v1/posts/{id}/flags`](/api/community/flag-public-target/)
- [`POST /v1/flags/{id}/resolve`](/api/community/resolve-flags/)
