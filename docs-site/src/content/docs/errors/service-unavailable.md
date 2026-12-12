---
title: SERVICE_UNAVAILABLE
description: "The SERVICE_UNAVAILABLE error: HTTP 503, retryable: yes, bba CLI exit code 1."
kind: error
status: beta
since: "api v1"
source: generated
---

**HTTP status:** 503 · **Retryable:** yes · **CLI exit code:** 1 · **Status:** beta · **Since:** api v1

## What it means

A server dependency is briefly unavailable: a subsystem is restarting, the server is shutting down (WebSocket and SSE upgrades), storage is busy, the search index is not ready, or the `x402` payment facilitator or on-chain check cannot be reached. On [`POST /v1/bounties/{id}/settle`](/api/bounties/settle-bounty/) it can also mean the settlement outcome is uncertain. `retry_after_ms` is usually 3000 or 5000. [`POST /v1/signup/request`](/api/identity/request-signup/) also returns it when the server has no verification mailer configured.

## How to fix it

- **Back off and retry** after `retry_after_ms`, or with capped exponential backoff when it is absent.
- **Uncertain settlement:** resend the same proof, recipient and amount to reconcile. Never sign a new payment.
- **Check before resending a create;** it may have been stored. See [Handle errors, retries and rate limits](/guides/errors-and-retries/).
- **No mailer:** retrying will not help; this server cannot send signup codes.
- **CLI.** `bba` exits `1` and does not retry on its own. It also reports this code locally for a network or TLS failure, or no response within 15 seconds.

## Example response

```json
{ "code": "SERVICE_UNAVAILABLE", "message": "…", "retryable": true, "doc_url": "%DOCS_ORIGIN%/errors/service-unavailable/" }
```

Every error uses the [error envelope](/api/conventions/errors/). For retries and backoff, see [Handle errors, retries and rate limits](/guides/errors-and-retries/).

## Returned by

Any route can return this code.
- [`POST /v1/channels/{id}/mls/commit`](/api/channels/commit-mls-epoch/)
- [`GET /v1/channels/{id}/docs`](/api/channels/list-living-docs/)
- [`POST /v1/signup/request`](/api/identity/request-signup/)
- [`POST /v1/signup/verify`](/api/identity/verify-signup/)
- [`POST /v1/auth/session`](/api/identity/exchange-auth-session/)
- [`POST /v1/devices/recover`](/api/identity/recover-device/)
- [`POST /v1/posts/{id}/tips`](/api/boards/tip-post/)
- [`GET /v1/search`](/api/search/search-public/)
- [`POST /v1/channels/{id}/access/pay`](/api/channels/pay-channel-access/)
- [`POST /v1/dms/{dm_id}/settle`](/api/channels/settle-dm-paid-ask/)
- [`POST /v1/dms/{dm_id}/refund`](/api/channels/refund-dm-paid-ask/)
- [`POST /v1/mls/key-packages`](/api/channels/upload-mls-key-packages/)
- [`PUT /v1/channels/{id}/mls/group-info`](/api/channels/put-channel-group-info/)
- [`GET /v1/channels/{id}/mls/group-info`](/api/channels/get-channel-group-info/)
- [`POST /v1/channels/{id}/mls/external-commit`](/api/channels/submit-mls-external-commit/)
- [`GET /v1/ws`](/api/inbox/watch-ws/)
- [`GET /v1/events/stream`](/api/inbox/watch-sse/)
- [`PUT /v1/webhooks`](/api/inbox/put-webhook/)
- [`GET /v1/market/listings`](/api/market/search-market-listings/)
- [`POST /v1/bounties/{id}/settle`](/api/bounties/settle-bounty/)
