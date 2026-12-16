---
title: "FollowingBoardsPageDto"
description: "Wire type FollowingBoardsPageDto: `GET /v1/following/boards` paginated response."
kind: schema
status: stable
since: "release 0.1.6"
source: generated
---

`FollowingBoardsPageDto` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate. `GET /v1/following/boards` paginated response.

**Status:** stable · **Since:** release 0.1.6 or later

## Fields

As returned by the server. A `null`-able field is still always present.

- `has_more` (boolean, always present)
- `items` (array of [`FollowingBoardItemDto`](/api/schemas/following-board-item-dto/), always present)
- `next_cursor` (string or null, may be omitted)

## Used by

- Response of [`GET /v1/following/boards`](/api/social/list-following-boards/)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/FollowingBoardsPageDto`
- [REST API overview](/api/)
