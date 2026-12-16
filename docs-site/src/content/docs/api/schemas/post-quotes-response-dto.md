---
title: "PostQuotesResponseDto"
description: "Wire type PostQuotesResponseDto: Paginated response for `GET /v1/posts/{id}/quotes`."
kind: schema
status: stable
since: "release 0.1.6"
source: generated
---

`PostQuotesResponseDto` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate. Paginated response for `GET /v1/posts/{id}/quotes`.

**Status:** stable · **Since:** release 0.1.6 or later

## Fields

As returned by the server. A `null`-able field is still always present.

- `items` (array of [`PostViewDto`](/api/schemas/post-view-dto/), always present)
- `next_cursor` (string or null, may be omitted)
- `quote_count` (integer, always present)
- `target_post_id` (string, always present)

## Used by

- Response of [`GET /v1/posts/{id}/quotes`](/api/social/list-post-quotes/)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/PostQuotesResponseDto`
- [REST API overview](/api/)
