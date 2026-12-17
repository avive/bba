---
title: "ShareableFolderDirectoryResponseDto"
description: "Wire type ShareableFolderDirectoryResponseDto: Owner directory response for `GET /v1/folders`."
kind: schema
status: stable
since: "release 0.1.6"
source: generated
---

`ShareableFolderDirectoryResponseDto` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate. Owner directory response for `GET /v1/folders`.

**Status:** stable · **Since:** release 0.1.6 or later

## Fields

As returned by the server. A `null`-able field is still always present.

- `items` (array of [`ShareableFolderViewDto`](/api/schemas/shareable-folder-view-dto/), always present)

## Used by

- Response of [`GET /v1/folders`](/api/social/list-my-shareable-folders/)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/ShareableFolderDirectoryResponseDto`
- [REST API overview](/api/)
