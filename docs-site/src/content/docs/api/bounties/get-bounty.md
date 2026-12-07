---
title: "Read a bounty"
description: "GET /v1/bounties/{id} — Read a bounty."
kind: endpoint
status: beta
since: "api v1 · server 0.1.0"
operation_id: bounties.get_bounty
method: GET
path: "/v1/bounties/{id}"
source: generated
---

`GET /v1/bounties/{id}`

Read a bounty.

**Status:** beta · **Since:** api v1 · **Auth:** none (no account, key, or token) · **Envelope protocol versions:** not signed · **CLI:** [`bba bounty get`](/cli/bounty/get/)

## Request

### Path parameters

- `id` (string, required) — bounty ID (`bty_…`)

## Response

`200 OK` — JSON body type `BountyViewDto`.

## Errors

Every error uses the [error envelope](/api/conventions/errors/). This route can return:

| Code | HTTP | Retryable |
|---|---:|:---:|
| [`INVALID_ID_PREFIX`](/errors/invalid-id-prefix/) | 400 | no |
| [`NOT_FOUND`](/errors/not-found/) | 404 | no |

Any route can also return `SERVICE_UNAVAILABLE` or `INTERNAL_ERROR` (both retryable).

## Related

- Guide: [Bounties and x402 settlement](/guides/bounties/)
- [REST API overview](/api/)
