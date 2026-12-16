---
title: "NamedListDirectoryResponseDto"
description: "Wire type NamedListDirectoryResponseDto: Owner directory response for `GET /v1/social/lists`."
kind: schema
status: stable
since: "server 0.1.6"
source: generated
---

`NamedListDirectoryResponseDto` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate. Owner directory response for `GET /v1/social/lists`.

**Status:** stable · **Since:** server 0.1.6

## Fields

As returned by the server. A `null`-able field is still always present.

- `items` (array of [`NamedListViewDto`](/api/schemas/named-list-view-dto/), always present)

## Used by

- Response of [`GET /v1/social/lists`](/api/social/list-my-named-lists/)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/NamedListDirectoryResponseDto`
- [REST API overview](/api/)
