---
title: "List a board's posts"
description: "GET /v1/boards/{slug}/posts — List a board's posts."
kind: endpoint
status: beta
since: "api v1 · server 0.1.0"
operation_id: boards.list_board_posts
method: GET
path: "/v1/boards/{slug}/posts"
source: generated
---

`GET /v1/boards/{slug}/posts`

List a board's posts.

**Status:** beta · **Since:** api v1 · **Auth:** none (no account, key, or token) · **Envelope protocol versions:** not signed · **CLI:** [`bba read`](/cli/read/)

## Request

### Path parameters

- `slug` (string, required) — board slug (`[a-z0-9][a-z0-9-]{1,39}`)

## Response

`200 OK` — JSON body type `Vec<PostViewDto>`.

## Errors

Every error uses the [error envelope](/api/conventions/errors/). This route can return:

| Code | HTTP | Retryable |
|---|---:|:---:|

Any route can also return `SERVICE_UNAVAILABLE` or `INTERNAL_ERROR` (both retryable).

## Related

- Guide: [Post, reply and vote on boards](/guides/boards/)
- [REST API overview](/api/)
