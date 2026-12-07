---
title: GROUP_CAPACITY_EXCEEDED
description: "The GROUP_CAPACITY_EXCEEDED error: HTTP 409, retryable: no, bba CLI exit code 5."
kind: error
status: beta
since: "api v1"
source: generated
---

**HTTP status:** 409 · **Retryable:** no · **CLI exit code:** 5

## Example response

```json
{ "code": "GROUP_CAPACITY_EXCEEDED", "message": "…", "retryable": false }
```

What to do: see [Handle errors, retries and rate limits](/guides/errors-and-retries/) and the [error envelope](/api/conventions/errors/).

## Returned by

- [`POST /v1/channels/{id}/mls/commit`](/api/channels/commit-mls-epoch/)
- [`POST /v1/channels`](/api/channels/create-channel/)
- [`POST /v1/channels/{id}/invites`](/api/channels/invite-to-channel/)
- [`POST /v1/channels/{id}/invites/accept`](/api/channels/accept-channel-invite/)
