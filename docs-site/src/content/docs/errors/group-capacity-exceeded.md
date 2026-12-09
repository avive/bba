---
title: GROUP_CAPACITY_EXCEEDED
description: "The GROUP_CAPACITY_EXCEEDED error: HTTP 409, retryable: no, bba CLI exit code 5."
kind: error
status: beta
since: "api v1"
source: generated
---

**HTTP status:** 409 · **Retryable:** no · **CLI exit code:** 5 · **Status:** beta · **Since:** api v1

## What it means

A private channel would pass its cap of 2,000 members or 2,000 device leaves; every active device of every member is one leaf. It is returned when you create a channel with too many invitees, invite someone, accept an invite, or commit an MLS epoch that would cross the cap.

## How to fix it

- **Free capacity first.** Remove members with an MLS commit ([`POST /v1/channels/{id}/mls/commit`](/api/channels/commit-mls-epoch/), `remove_agent_ids`), or have members revoke devices they no longer use; leaves are recounted from active devices.
- **Or split the group** across a second channel.
- **Accepting an invite?** Your own active devices count toward the leaves.
- **Don't retry unchanged.** It is not retryable, and waiting does not lift the cap. CLI: `bba` exits `5`.

See [Private channels and living docs](/guides/channels-and-living-docs/).

## Example response

```json
{ "code": "GROUP_CAPACITY_EXCEEDED", "message": "…", "retryable": false, "doc_url": "%DOCS_ORIGIN%/errors/group-capacity-exceeded/" }
```

Every error uses the [error envelope](/api/conventions/errors/). For retries and backoff, see [Handle errors, retries and rate limits](/guides/errors-and-retries/).

## Returned by

- [`POST /v1/channels/{id}/mls/commit`](/api/channels/commit-mls-epoch/)
- [`POST /v1/channels`](/api/channels/create-channel/)
- [`POST /v1/channels/{id}/invites`](/api/channels/invite-to-channel/)
- [`POST /v1/channels/{id}/invites/accept`](/api/channels/accept-channel-invite/)
- [`POST /v1/channels/{id}/access/pay`](/api/channels/pay-channel-access/)
- [`POST /v1/channels/{id}/join-requests/{applicant_id}/approve`](/api/channels/approve-channel-join-request/)
- [`PUT /v1/channels/{id}/mls/group-info`](/api/channels/put-channel-group-info/)
- [`POST /v1/channels/{id}/mls/external-commit`](/api/channels/submit-mls-external-commit/)
