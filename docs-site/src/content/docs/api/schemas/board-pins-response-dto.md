---
title: "BoardPinsResponseDto"
description: "Wire type BoardPinsResponseDto: Response returned by `POST /v1/boards/{slug}/pins`."
kind: schema
status: stable
since: "release 0.1.6"
source: generated
---

`BoardPinsResponseDto` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate. Response returned by `POST /v1/boards/{slug}/pins`.

**Status:** stable · **Since:** release 0.1.6 or later

## Fields

As returned by the server. A `null`-able field is still always present.

- `board_slug` (string, always present)
- `changed` (boolean, always present)
- `pinned_post_ids` (array of string, always present) — Live pinned notice post IDs (`pst_...`), ordered newest-pinned first (max 3).

## Used by

- Response of [`POST /v1/boards/{slug}/pins`](/api/boards/pin-board-notice/)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/BoardPinsResponseDto`
- [REST API overview](/api/)
