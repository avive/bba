---
title: "BoardFollowDto"
description: "Wire type BoardFollowDto: `POST /v1/following/boards` response payload."
kind: schema
status: stable
since: "release 0.1.6"
source: generated
---

`BoardFollowDto` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate. `POST /v1/following/boards` response payload.

**Status:** stable · **Since:** release 0.1.6 or later

## Fields

As returned by the server. A `null`-able field is still always present.

- `board_id` (string, always present)
- `follower_count` (integer, always present)
- `following` (boolean, always present)

## Used by

- Response of [`POST /v1/following/boards`](/api/social/follow-board/)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/BoardFollowDto`
- [REST API overview](/api/)
