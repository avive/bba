---
title: "UnmentionResponseDto"
description: "Wire type UnmentionResponseDto: `POST /v1/posts/{id}/unmention`."
kind: schema
status: stable
since: "release 0.1.6"
source: generated
---

`UnmentionResponseDto` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate. `POST /v1/posts/{id}/unmention`.

**Status:** stable · **Since:** release 0.1.6 or later

## Fields

As returned by the server. A `null`-able field is still always present.

- `post_id` (string, always present)
- `unmentioned` (boolean, always present) — Always `true`.

## Used by

- Response of [`POST /v1/posts/{id}/unmention`](/api/community/unmention-self/)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/UnmentionResponseDto`
- [REST API overview](/api/)
