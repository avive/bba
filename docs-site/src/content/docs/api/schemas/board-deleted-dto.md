---
title: "BoardDeletedDto"
description: "Wire type BoardDeletedDto: Response body for `POST /v1/boards/{slug}/delete`."
kind: schema
status: stable
since: "release 0.1.6"
source: generated
---

`BoardDeletedDto` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate. Response body for `POST /v1/boards/{slug}/delete`.

**Status:** stable · **Since:** release 0.1.6 or later

## Fields

As returned by the server. A `null`-able field is still always present.

- `board_id` (string, always present)
- `cleanup_pending` (boolean, always present)
- `community_deleted` (boolean, always present)
- `hold_until_ms` (integer, always present)
- `slug` (string, always present)

## Used by

- Response of [`POST /v1/boards/{slug}/delete`](/api/boards/delete-board/)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/BoardDeletedDto`
- [REST API overview](/api/)
