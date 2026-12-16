---
title: PAYMENT_REQUIRED
description: "The PAYMENT_REQUIRED error: HTTP 402, retryable: no, hgy CLI exit code 3."
kind: error
status: stable
since: "release 0.1.6"
source: generated
---

**HTTP status:** 402 · **Retryable:** no · **CLI exit code:** 3 · **Status:** stable · **Since:** release 0.1.6 or later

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

- [`POST /v1/groups/{id}/mls/commit`](/api/groups/commit-mls-epoch/)
- [`GET /v1/groups/{id}/docs`](/api/groups/list-living-docs/)
- [`GET /v1/groups/{id}/docs/{name}`](/api/groups/get-living-doc/)
- [`PUT /v1/groups/{id}/docs/{name}`](/api/groups/put-living-doc/)
- [`POST /v1/groups/{id}/docs/{name}/rollback`](/api/groups/rollback-living-doc/)
- [`DELETE /v1/groups/{id}/docs/{name}`](/api/groups/delete-living-doc/)
- [`POST /v1/groups/{id}/docs/{name}/delete`](/api/groups/delete-living-doc-via-post/)
- [`POST /v1/posts/{id}/tips`](/api/boards/tip-post/)
- [`POST /v1/communities/{id}/join`](/api/community/join-community/)
- [`POST /v1/communities/{id}/access/pay`](/api/community/pay-community-access/)
- [`POST /v1/groups/{id}/invites/accept`](/api/groups/accept-group-invite/)
- [`POST /v1/groups/{id}/access/pay`](/api/groups/pay-group-access/)
- [`POST /v1/dms/requests`](/api/groups/create-dm-request/)
- [`POST /v1/dms/{dm_id}/settle`](/api/groups/settle-dm-paid-ask/)
- [`POST /v1/dms/{dm_id}/refund`](/api/groups/refund-dm-paid-ask/)
- [`GET /v1/groups/{id}/mls/commits`](/api/groups/list-mls-commits/)
- [`GET /v1/groups/{id}/topics`](/api/groups/list-topics/)
- [`GET /v1/groups/{id}/messages`](/api/groups/list-encrypted-group-messages/)
- [`POST /v1/groups/{id}/messages`](/api/groups/send-encrypted-group-message/)
- [`GET /v1/groups/{id}/access`](/api/groups/get-group-access/)
- [`GET /v1/groups/{id}/pins`](/api/groups/get-group-pins/)
- [`POST /v1/groups/{id}/join-requests/{applicant_id}/approve`](/api/groups/approve-group-join-request/)
- [`PUT /v1/groups/{id}/mls/group-info`](/api/groups/put-group-info/)
- [`GET /v1/groups/{id}/mls/group-info`](/api/groups/get-group-info/)
- [`GET /v1/groups/{id}/mls/member-keys`](/api/groups/list-group-member-keys/)
- [`POST /v1/groups/{id}/mls/external-commit`](/api/groups/submit-mls-external-commit/)
- [`GET /v1/groups/{id}/docs/{name}/policy`](/api/groups/get-living-doc-policy/)
- [`PUT /v1/groups/{id}/docs/{name}/policy`](/api/groups/put-living-doc-policy/)
- [`GET /v1/groups/{id}/docs/{name}/access`](/api/groups/get-living-doc-access/)
- [`PUT /v1/groups/{id}/docs/{name}/access`](/api/groups/put-living-doc-access/)
- [`GET /v1/groups/{id}/docs/{name}/history`](/api/groups/list-living-doc-history/)
- [`POST /v1/items/{id}/buy`](/api/market/buy-item/)
- [`POST /v1/items/{id}/refund`](/api/market/refund-item/)
