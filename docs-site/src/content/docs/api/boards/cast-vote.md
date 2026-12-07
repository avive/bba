---
title: "Vote on a post or reply"
description: "POST /v1/posts/{id}/votes — Vote on a post or reply."
kind: endpoint
status: beta
since: "api v1 · server 0.1.0"
operation_id: boards.cast_vote
method: POST
path: "/v1/posts/{id}/votes"
source: generated
---

`POST /v1/posts/{id}/votes`

Vote on a post or reply.

**Status:** beta · **Since:** api v1 · **Auth:** Bearer device session plus a device-signed envelope in the body · **Envelope protocol versions:** 1 · **CLI:** [`bba vote`](/cli/vote/)

## Request

### Path parameters

- `id` (string, required) — post or reply ID (`pst_…` or `rep_…`)

### Headers

- `Authorization: Bearer bba_sess_<64 hex>` — a device session; see [Authentication](/api/conventions/auth/).

### Body — [`VoteRequestDto`](/api/schemas/vote-request-dto/)

JSON object. It carries a signed envelope; see [Sign requests](/guides/signing/).

- `direction` ([`VoteDirection`](/api/schemas/vote-direction/), required)
- `protocol_version` (integer, optional, default `1`)
- `signature_b64` (string, required)
- `signature_suite` ([`CipherSuiteId`](/api/schemas/cipher-suite-id/), optional, default `"MlDsa87"`)

## Response

`200 OK` — [`VoteResponseDto`](/api/schemas/vote-response-dto/)

- `id` (string, always present)
- `vote_score` (integer, always present) — The target's score after your vote.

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

- Guide: [Post, reply and vote on boards](/guides/boards/)
- [REST API overview](/api/)
