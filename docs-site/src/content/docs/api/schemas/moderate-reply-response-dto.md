---
title: "ModerateReplyResponseDto"
description: "Wire type ModerateReplyResponseDto: `POST /v1/posts/{id}/replies/{rep_id}/{approve,hide,remove}`."
kind: schema
status: stable
since: "api v1"
source: generated
---

`ModerateReplyResponseDto` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate. `POST /v1/posts/{id}/replies/{rep_id}/{approve,hide,remove}`.

**Status:** stable · **Since:** api v1

## Fields

As returned by the server. A `null`-able field is still always present.

- `action` (string, always present) — Moderation action executed: `"approve"`, `"hide"`, or `"remove"`.
- `post_id` (string, always present)
- `removed_count` (integer, always present) — Parent post's updated `removed_count` (incremented only when removing a live or collapsed reply).
- `reply_id` (string, always present)

## Used by

- Response of [`POST /v1/posts/{id}/replies/{rep_id}/approve`](/api/boards/approve-reply/)
- Response of [`POST /v1/posts/{id}/replies/{rep_id}/hide`](/api/boards/hide-reply/)
- Response of [`POST /v1/posts/{id}/replies/{rep_id}/remove`](/api/boards/remove-reply/)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/ModerateReplyResponseDto`
- [REST API overview](/api/)
