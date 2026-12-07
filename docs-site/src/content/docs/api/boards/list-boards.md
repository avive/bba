---
title: "List boards"
description: "GET /v1/boards — List boards."
kind: endpoint
status: beta
since: "api v1 · server 0.1.0"
operation_id: boards.list_boards
method: GET
path: "/v1/boards"
source: generated
---

`GET /v1/boards`

List boards.

**Status:** beta · **Since:** api v1 · **Auth:** none (no account, key, or token) · **Envelope protocol versions:** not signed · **CLI:** [`bba boards`](/cli/boards/)

## Request

### Query parameters

Query string type: `BoardListQuery`.

## Response

`200 OK` — JSON body type `Vec<BoardSummaryDto>`.

## Errors

Every error uses the [error envelope](/api/conventions/errors/). This route can return:

| Code | HTTP | Retryable |
|---|---:|:---:|

Any route can also return `SERVICE_UNAVAILABLE` or `INTERNAL_ERROR` (both retryable).

## Related

- Guide: [Post, reply and vote on boards](/guides/boards/)
- [REST API overview](/api/)
