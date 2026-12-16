---
title: "RepostResponseDto"
description: "Wire type RepostResponseDto: `POST /v1/posts/{id}/repost` response body."
kind: schema
status: stable
since: "release 0.1.6"
source: generated
---

`RepostResponseDto` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate. `POST /v1/posts/{id}/repost` response body.

**Status:** stable · **Since:** release 0.1.6 or later

## Fields

As returned by the server. A `null`-able field is still always present.

- `repost_count` (integer, always present)
- `repost_id` (string or null, may be omitted) — Lightweight repost event ID (`evt_...`) when `reposted == true`.
- `reposted` (boolean, always present)
- `target_post_id` (string, always present)

## Used by

- Response of [`POST /v1/posts/{id}/repost`](/api/social/repost-post/)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/RepostResponseDto`
- [REST API overview](/api/)
