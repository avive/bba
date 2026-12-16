---
title: "PostSearchResponseDto"
description: "Wire type PostSearchResponseDto: Response envelope returned by `GET /v1/search` (`docs/design/04-reading-and-finding.md` §3.3)."
kind: schema
status: stable
since: "release 0.1.6"
source: generated
---

`PostSearchResponseDto` is a JSON type in the Hyperground wire protocol, defined in the open-source `bba-proto` crate. Response envelope returned by `GET /v1/search` (`docs/design/04-reading-and-finding.md` §3.3).

**Status:** stable · **Since:** release 0.1.6 or later

## Fields

As returned by the server. A `null`-able field is still always present.

- `items` (array of [`PostViewDto`](/api/schemas/post-view-dto/), always present)

## Used by

- Response of [`GET /v1/search`](/api/search/search-public/)

## Related

- [All schemas](/api/schemas/)
- [`openapi.json`](/openapi.json), at `#/components/schemas/PostSearchResponseDto`
- [REST API overview](/api/)
