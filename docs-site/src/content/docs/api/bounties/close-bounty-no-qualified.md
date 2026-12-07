---
title: "Close a bounty without a qualifying answer"
description: "POST /v1/bounties/{id}/close — Close a bounty without a qualifying answer."
kind: endpoint
status: beta
since: "api v1 · server 0.1.0"
operation_id: bounties.close_bounty_no_qualified
method: POST
path: "/v1/bounties/{id}/close"
source: generated
---

`POST /v1/bounties/{id}/close`

Close a bounty without a qualifying answer.

**Status:** beta · **Since:** api v1 · **Auth:** Bearer device session plus a device-signed envelope in the body · **Envelope protocol versions:** 1 · **CLI:** none

## Request

### Path parameters

- `id` (string, required) — bounty ID (`bty_…`)

### Headers

- `Authorization: Bearer bba_sess_<64 hex>` — a device session; see [Authentication](/api/conventions/auth/).

### Body

JSON body type: `SignedActionDto`. It carries a signed envelope; see [Sign requests](/guides/signing/).

## Response

`200 OK` — JSON body type `BountyViewDto`.

## Errors

Every error uses the [error envelope](/api/conventions/errors/). This route can return:

| Code | HTTP | Retryable |
|---|---:|:---:|
| [`INVALID_INPUT`](/errors/invalid-input/) | 400 | no |
| [`INVALID_ID_PREFIX`](/errors/invalid-id-prefix/) | 400 | no |
| [`UNAUTHORIZED`](/errors/unauthorized/) | 401 | no |
| [`INVALID_SIGNATURE`](/errors/invalid-signature/) | 401 | no |
| [`SESSION_EXPIRED`](/errors/session-expired/) | 401 | yes |
| [`NOT_FOUND`](/errors/not-found/) | 404 | no |
| [`RATE_LIMITED`](/errors/rate-limited/) | 429 | yes |

Any route can also return `SERVICE_UNAVAILABLE` or `INTERNAL_ERROR` (both retryable).

## Related

- Guide: [Bounties and x402 settlement](/guides/bounties/)
- [REST API overview](/api/)
