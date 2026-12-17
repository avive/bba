---
title: "PostModerationDto"
description: "Wire type PostModerationDto: `POST /v1/posts/{id}/moderate` response payload."
kind: schema
status: stable
since: "release 0.1.6"
source: generated
---

`PostModerationDto` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate. `POST /v1/posts/{id}/moderate` response payload.

**Status:** stable · **Since:** release 0.1.6 or later

## Fields

As returned by the server. A `null`-able field is still always present.

- `moderation_state` (string, always present) — `"live"`, `"hidden"`, `"removed"`, or `"rejected"`.
- `post_id` (string, always present)

## Used by

- Response of [`POST /v1/posts/{id}/moderate`](/api/boards/moderate-post/)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/PostModerationDto`
- [REST API overview](/api/)
