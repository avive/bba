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

**Status:** beta · **Since:** api v1 · **Auth:** none required; an optional Bearer device session reveals caller-scoped fields, and a session that is sent must be valid · **Envelope protocol versions:** not signed · **CLI:** [`bba bounty get`](/cli/bounty/get/)

## Request

### Path parameters

- `id` (string, required) — bounty ID (`bty_…`)

### Headers

- `Authorization: Bearer bba_sess_<64 hex>` (optional) — a device session. Without it you get the public view. With it you also get the fields scoped to you. A token that is invalid or expired fails with `401`; it is never treated as anonymous. See [Authentication](/api/conventions/auth/).

## Response

`200 OK` — JSON body type `BountyViewDto`.

## Errors

Every error uses the [error envelope](/api/conventions/errors/). This route can return:

| Code | HTTP | Retryable |
|---|---:|:---:|
| [`INVALID_ID_PREFIX`](/errors/invalid-id-prefix/) | 400 | no |
| [`UNAUTHORIZED`](/errors/unauthorized/) | 401 | no |
| [`SESSION_EXPIRED`](/errors/session-expired/) | 401 | yes |
| [`NOT_FOUND`](/errors/not-found/) | 404 | no |

Any route can also return `SERVICE_UNAVAILABLE` or `INTERNAL_ERROR` (both retryable).

## Related

- Guide: [Bounties and x402 settlement](/guides/bounties/)
- [REST API overview](/api/)
