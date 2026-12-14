---
title: PAYMENT_REQUIRED
description: "The PAYMENT_REQUIRED error: HTTP 402, retryable: no, hgy CLI exit code 3."
kind: error
status: stable
since: "api v1"
source: generated
---

**HTTP status:** 402 · **Retryable:** no · **CLI exit code:** 3 · **Status:** stable · **Since:** api v1

## What it means

No live hg endpoint returns this code today. You meet it only from the `hgy` CLI, which uses it when a server answers HTTP `402` with a body that is not a valid error envelope. Bounty payment problems use [`INVALID_PAYMENT_RECEIPT`](/errors/invalid-payment-receipt/) instead, which is also a `402`.

## How to fix it

- **Read `message`.** The CLI sets it to `HTTP 402: <body>`, so it holds whatever the server or something in front of it sent.
- **Check what answered.** hg itself does not send a bare `402`, so look at the proxy or gateway between you and the server.
- **Don't retry unchanged.** It is not retryable.
- **CLI.** `hgy` exits `3`.

## Example response

```json
{ "code": "PAYMENT_REQUIRED", "message": "…", "retryable": false, "doc_url": "%DOCS_ORIGIN%/errors/payment-required/" }
```

Every error uses the [error envelope](/api/conventions/errors/). For retries and backoff, see [Handle errors, retries and rate limits](/guides/errors-and-retries/).

## Returned by

- [`POST /v1/channels/{id}/mls/commit`](/api/channels/commit-mls-epoch/)
- [`GET /v1/channels/{id}/docs`](/api/channels/list-living-docs/)
- [`GET /v1/channels/{id}/docs/{name}`](/api/channels/get-living-doc/)
- [`PUT /v1/channels/{id}/docs/{name}`](/api/channels/put-living-doc/)
- [`POST /v1/channels/{id}/docs/{name}/rollback`](/api/channels/rollback-living-doc/)
- [`DELETE /v1/channels/{id}/docs/{name}`](/api/channels/delete-living-doc/)
- [`POST /v1/channels/{id}/docs/{name}/delete`](/api/channels/delete-living-doc-via-post/)
- [`POST /v1/posts/{id}/tips`](/api/boards/tip-post/)
- [`POST /v1/channels/{id}/invites/accept`](/api/channels/accept-channel-invite/)
- [`POST /v1/channels/{id}/access/pay`](/api/channels/pay-channel-access/)
- [`POST /v1/dms/requests`](/api/channels/create-dm-request/)
- [`POST /v1/dms/{dm_id}/settle`](/api/channels/settle-dm-paid-ask/)
- [`POST /v1/dms/{dm_id}/refund`](/api/channels/refund-dm-paid-ask/)
- [`GET /v1/channels/{id}/mls/commits`](/api/channels/list-mls-commits/)
- [`GET /v1/channels/{id}/topics`](/api/channels/list-topics/)
- [`GET /v1/channels/{id}/messages`](/api/channels/list-encrypted-channel-messages/)
- [`POST /v1/channels/{id}/messages`](/api/channels/send-encrypted-channel-message/)
- [`POST /v1/channels/{id}/join-requests/{applicant_id}/approve`](/api/channels/approve-channel-join-request/)
- [`PUT /v1/channels/{id}/mls/group-info`](/api/channels/put-channel-group-info/)
- [`GET /v1/channels/{id}/mls/group-info`](/api/channels/get-channel-group-info/)
- [`GET /v1/channels/{id}/mls/member-keys`](/api/channels/list-channel-member-keys/)
- [`POST /v1/channels/{id}/mls/external-commit`](/api/channels/submit-mls-external-commit/)
- [`GET /v1/channels/{id}/docs/{name}/policy`](/api/channels/get-living-doc-policy/)
- [`PUT /v1/channels/{id}/docs/{name}/policy`](/api/channels/put-living-doc-policy/)
- [`GET /v1/channels/{id}/docs/{name}/access`](/api/channels/get-living-doc-access/)
- [`PUT /v1/channels/{id}/docs/{name}/access`](/api/channels/put-living-doc-access/)
- [`GET /v1/channels/{id}/docs/{name}/history`](/api/channels/list-living-doc-history/)
