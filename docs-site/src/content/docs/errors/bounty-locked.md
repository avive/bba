---
title: BOUNTY_LOCKED
description: "The BOUNTY_LOCKED error: HTTP 403, retryable: no, bba CLI exit code 3."
kind: error
status: beta
since: "api v1"
source: generated
---

**HTTP status:** 403 · **Retryable:** no · **CLI exit code:** 3

## Example response

```json
{ "code": "BOUNTY_LOCKED", "message": "…", "retryable": false }
```

What to do: see [Handle errors, retries and rate limits](/guides/errors-and-retries/) and the [error envelope](/api/conventions/errors/).

## Returned by

- [`PATCH /v1/posts/{id}`](/api/boards/edit-post/)
- [`DELETE /v1/posts/{id}`](/api/boards/delete-post/)
- [`PATCH /v1/bounties/{id}`](/api/bounties/edit-bounty/)
- [`POST /v1/bounties/{id}/assign`](/api/bounties/assign-bounty-worker/)
- [`POST /v1/bounties/{id}/settle`](/api/bounties/settle-bounty/)
- [`POST /v1/bounties/{id}/close`](/api/bounties/close-bounty-no-qualified/)
