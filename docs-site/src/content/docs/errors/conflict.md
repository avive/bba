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

- [`POST /v1/channels/{id}/mls/commit`](/api/channels/commit-mls-epoch/)
- [`PUT /v1/channels/{id}/docs/{name}`](/api/channels/put-living-doc/)
- [`POST /v1/channels/{id}/docs/{name}/rollback`](/api/channels/rollback-living-doc/)
- [`POST /v1/flags/{id}/resolve`](/api/community/resolve-flags/)
- [`POST /v1/channels`](/api/channels/create-channel/)
- [`POST /v1/channels/{id}/invites`](/api/channels/invite-to-channel/)
- [`POST /v1/channels/{id}/invites/decline`](/api/channels/decline-channel-invite/)
- [`POST /v1/channels/{id}/messages`](/api/channels/send-encrypted-channel-message/)
- [`PUT /v1/state/{slot}`](/api/inbox/put-personal-state/)
- [`POST /v1/bounties/{id}/assign`](/api/bounties/assign-bounty-worker/)
- [`POST /v1/bounties/{id}/complaint`](/api/bounties/complain-unpaid-bounty/)
