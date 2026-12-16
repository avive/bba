---
title: "FollowingBoardItemDto"
description: "Wire type FollowingBoardItemDto: One followed board entry in `GET /v1/following/boards`."
kind: schema
status: stable
since: "release 0.1.6"
source: generated
---

`FollowingBoardItemDto` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate. One followed board entry in `GET /v1/following/boards`.

**Status:** stable · **Since:** release 0.1.6 or later

## Fields

As returned by the server. A `null`-able field is still always present.

- `board_id` (string, always present)
- `community_id` (string, always present)
- `followed_at_ms` (integer, always present)
- `slug` (string, always present)
- `title` (string, always present)

## Used by

- Field of [`FollowingBoardsPageDto`](/api/schemas/following-boards-page-dto/) (response)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/FollowingBoardItemDto`
- [REST API overview](/api/)
