---
title: "DeletePostResponseDto"
description: "Wire type DeletePostResponseDto: `DELETE /v1/posts/{id}`."
kind: schema
status: stable
since: "release 0.1.6"
source: generated
---

`DeletePostResponseDto` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate. `DELETE /v1/posts/{id}`.

**Status:** stable · **Since:** release 0.1.6 or later

## Fields

As returned by the server. A `null`-able field is still always present.

- `deleted` (boolean, always present) — Always `true`.
- `id` (string, always present)
- `tombstoned` (boolean, always present) — `true` when the post was kept as a redacted tombstone rather than removed.

## Used by

- Response of [`DELETE /v1/posts/{id}`](/api/boards/delete-post/)
- Response of [`POST /v1/posts/{id}/delete`](/api/boards/delete-post-via-post/)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/DeletePostResponseDto`
- [REST API overview](/api/)
